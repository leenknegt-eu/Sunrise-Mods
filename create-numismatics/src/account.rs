//! Bank accounts, their trust lists and sub-accounts, ported from upstream's
//! `content/backend/BankAccount.java`, `sub_authorization/` and `Limit.java`.

use crate::coin::Coin;
use mod_api::{Compound, Tag};
use std::collections::BTreeMap;

/// Upstream's `BankAccount.MAX_STANDARD_BALANCE`: `Integer.MAX_VALUE >> 1`, a
/// margin below the int maximum so additions cannot overflow.
pub const MAX_STANDARD_BALANCE: i32 = i32::MAX >> 1;

/// Upstream's `BankAccount.Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountType {
    Player,
    BlazeBanker,
}

impl AccountType {
    pub fn use_trust_list(self) -> bool {
        matches!(self, AccountType::BlazeBanker)
    }

    pub fn has_label(self) -> bool {
        matches!(self, AccountType::BlazeBanker)
    }

    pub fn name(self) -> &'static str {
        match self {
            AccountType::Player => "PLAYER",
            AccountType::BlazeBanker => "BLAZE_BANKER",
        }
    }

    /// `Type.read(CompoundTag)`: the saved name, `PLAYER` for anything unknown.
    pub fn read(tag: &Compound) -> AccountType {
        match text(tag, "AccountType").to_ascii_uppercase().as_str() {
            "BLAZE_BANKER" => AccountType::BlazeBanker,
            _ => AccountType::Player,
        }
    }

    pub fn write(self, tag: &mut Compound) {
        tag.insert("AccountType".into(), Tag::String(self.name().into()));
    }
}

/// One player or automation acting on an account, upstream's `Authorization`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Authorization {
    Player {
        /// The acting player's UUID, when known.
        personal_id: Option<u128>,
        /// The sub-account (or card) authorization UUID.
        authorization_id: u128,
    },
    Automation {
        personal_id: Option<u128>,
        authorization_id: u128,
    },
    #[allow(dead_code)] // Built by tests and the unported automation paths.
    Anonymous {
        authorization_id: u128,
    },
}

impl Authorization {
    pub fn is_human(&self) -> bool {
        matches!(self, Authorization::Player { .. })
    }

    pub fn personal_id(&self) -> Option<u128> {
        match self {
            Authorization::Player { personal_id, .. }
            | Authorization::Automation { personal_id, .. } => *personal_id,
            Authorization::Anonymous { .. } => None,
        }
    }

    pub fn authorization_id(&self) -> u128 {
        match self {
            Authorization::Player {
                authorization_id, ..
            }
            | Authorization::Automation {
                authorization_id, ..
            }
            | Authorization::Anonymous { authorization_id } => *authorization_id,
        }
    }
}

/// Upstream's `AuthorizationType`, the trust modes of a sub-account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthorizationType {
    #[default]
    TrustedPlayers,
    TrustedAutomation,
    Anybody,
}

impl AuthorizationType {
    pub const ALL: [AuthorizationType; 3] = [
        AuthorizationType::TrustedPlayers,
        AuthorizationType::TrustedAutomation,
        AuthorizationType::Anybody,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AuthorizationType::TrustedPlayers => "trusted_players",
            AuthorizationType::TrustedAutomation => "trusted_automation",
            AuthorizationType::Anybody => "anybody",
        }
    }

    /// `AuthorizationType.deserialize`: the saved name, `TRUSTED_PLAYERS` when unknown.
    pub fn deserialize(text: &str) -> AuthorizationType {
        let text = text.to_ascii_lowercase();
        AuthorizationType::ALL
            .into_iter()
            .find(|t| t.name() == text)
            .unwrap_or_default()
    }
}

/// A sub-account's spending limit in spurs, upstream's `Limit`: an optional
/// total and how much of it was spent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limit {
    limit: Option<i64>,
    spent: i64,
}

#[allow(dead_code)] // Part of upstream's Limit API; the menus that use it are not ported yet.
impl Limit {
    pub fn new(limit: Option<i32>) -> Limit {
        Limit::with_spent(limit, 0)
    }

    pub fn with_spent(limit: Option<i32>, spent: i32) -> Limit {
        let limit = limit.map(i64::from);
        // Upstream resets the spent amount when there is no limit.
        let spent = if limit.is_none() { 0 } else { i64::from(spent) };
        Limit { limit, spent }
    }

    pub fn limit(&self) -> Option<i64> {
        self.limit
    }

    pub fn spent(&self) -> i64 {
        self.spent
    }

    pub fn has_limit(&self) -> bool {
        self.limit.is_some()
    }

    /// Whether `amount` fits under the limit, and (unless simulating) spends it.
    pub fn spend(&mut self, amount: i32, simulate: bool) -> bool {
        if amount < 0 {
            return false;
        }
        if let Some(limit) = self.limit
            && i64::from(amount) + self.spent > limit
        {
            return false;
        }
        if !simulate && self.limit.is_some() {
            self.spent += i64::from(amount);
        }
        true
    }

    pub fn set_limit(&mut self, limit: Option<i32>, reset_spent: bool) {
        self.limit = limit.map(i64::from);
        if reset_spent || self.limit.is_none() {
            self.spent = 0;
        }
    }

    pub fn write(&self) -> Compound {
        let mut tag = Compound::new();
        if let Some(limit) = self.limit {
            tag.insert("limit".into(), Tag::Int(limit as i32));
        }
        tag.insert("spent".into(), Tag::Int(self.spent as i32));
        tag
    }

    pub fn read(tag: &Compound) -> Limit {
        let limit = match tag.get(&"limit".into()) {
            Some(Tag::Int(v)) => Some(*v),
            _ => None,
        };
        let spent = int(tag, "spent");
        Limit::with_spent(limit, spent)
    }
}

/// A sub-account of a bank account, upstream's `SubAccount`: a labelled
/// authorization ID with its own trust list and limit.
#[derive(Clone, Debug, PartialEq)]
pub struct SubAccount {
    pub label: String,
    pub authorization_id: u128,
    pub authorization_type: AuthorizationType,
    pub total_limit: Limit,
    /// Upstream keeps this list special: the parent's owner is not
    /// automatically in it.
    pub trust_list: Vec<u128>,
}

impl SubAccount {
    pub fn new(label: impl Into<String>, authorization_id: u128) -> SubAccount {
        SubAccount {
            label: label.into(),
            authorization_id,
            authorization_type: AuthorizationType::TrustedPlayers,
            total_limit: Limit::new(None),
            trust_list: Vec::new(),
        }
    }

    pub fn is_authorized(&self, request: &Authorization) -> bool {
        if request.authorization_id() != self.authorization_id {
            return false;
        }
        match self.authorization_type {
            AuthorizationType::TrustedPlayers => {
                request.is_human()
                    && request
                        .personal_id()
                        .is_some_and(|id| self.trust_list.contains(&id))
            }
            AuthorizationType::TrustedAutomation => request
                .personal_id()
                .is_some_and(|id| self.trust_list.contains(&id)),
            AuthorizationType::Anybody => true,
        }
    }

    /// The most this sub-account may spend now: the parent's balance, capped
    /// by what is left of the limit.
    #[allow(dead_code)] // Used by tests and the unported card menus.
    pub fn max_withdrawal(&self, parent_balance: i32) -> i32 {
        let mut max = parent_balance;
        if let Some(limit) = self.total_limit.limit() {
            max = max.min((limit - self.total_limit.spent()).clamp(0, i64::from(i32::MAX)) as i32);
        }
        max
    }

    pub fn write(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("label".into(), Tag::String(self.label.as_str().into()));
        tag.insert(
            "authorizationID".into(),
            uuid_tag(self.authorization_id),
        );
        tag.insert(
            "authorizationType".into(),
            Tag::String(self.authorization_type.name().into()),
        );
        tag.insert("TotalLimit".into(), Tag::Compound(self.total_limit.write()));
        tag.insert(
            "TrustListInv".into(),
            Tag::Compound(trust_list_write(&self.trust_list)),
        );
        tag
    }

    pub fn read(tag: &Compound) -> SubAccount {
        let mut sub = SubAccount::new(text(tag, "label"), uuid(tag, "authorizationID"));
        sub.authorization_type =
            AuthorizationType::deserialize(&text(tag, "authorizationType"));
        if let Some(Tag::Compound(limit)) = tag.get(&"TotalLimit".into()) {
            sub.total_limit = Limit::read(limit);
        }
        sub.trust_list = trust_list_read(tag, "TrustListInv");
        sub
    }
}

/// A UUID list as Java's `NBTHelper.writeCompoundList` writes it: compounds with
/// one `UUID` each.
pub fn uuid_list_write(list: &[u128]) -> Tag {
    Tag::List(
        list.iter()
            .map(|id| {
                let mut entry = Compound::new();
                entry.insert("UUID".into(), uuid_tag(*id));
                Tag::Compound(entry)
            })
            .collect(),
    )
}

/// Reads [`uuid_list_write`]'s form; entries without a UUID are skipped.
pub fn uuid_list_read(tag: Option<&Tag>) -> Vec<u128> {
    let Some(Tag::List(entries)) = tag else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| match entry {
            Tag::Compound(entry) => entry.get(&"UUID".into()).and_then(tag_uuid),
            _ => None,
        })
        .collect()
}

/// The stored form of a trust list, as upstream's `TrustListContainer` keeps it:
/// a container's worth of `id_card` items, which is what a trust list is edited
/// through. Only the account UUIDs are kept here.
pub fn trust_list_write(list: &[u128]) -> Compound {
    let mut tag = Compound::new();
    tag.insert("Size".into(), Tag::Int(list.len() as i32));
    let items: Vec<Tag> = list
        .iter()
        .map(|id| {
            let mut item = Compound::new();
            item.insert("id".into(), uuid_tag(*id));
            Tag::Compound(item)
        })
        .collect();
    tag.insert("Items".into(), Tag::List(items));
    tag
}

pub fn trust_list_read(container: &Compound, key: &str) -> Vec<u128> {
    let Some(Tag::Compound(tag)) = container.get(&key.into()) else {
        return Vec::new();
    };
    let Some(Tag::List(items)) = tag.get(&"Items".into()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match item {
            Tag::Compound(c) => Some(uuid(c, "id")),
            _ => None,
        })
        .collect()
}

/// A bank account, upstream's `BankAccount`.
#[derive(Clone, Debug, PartialEq)]
pub struct BankAccount {
    pub id: u128,
    pub kind: AccountType,
    balance: i32,
    additional_balance: i64,
    pub trust_list: Option<Vec<u128>>,
    pub sub_accounts: Option<BTreeMap<u128, SubAccount>>,
    pub label: Option<String>,
}

#[allow(dead_code)] // The full account model upstream's machines and menus use.
impl BankAccount {
    pub fn new(id: u128, kind: AccountType) -> BankAccount {
        BankAccount::with_balance(id, kind, 0)
    }

    pub fn with_balance(id: u128, kind: AccountType, balance: i32) -> BankAccount {
        BankAccount {
            id,
            kind,
            balance,
            additional_balance: 0,
            trust_list: kind.use_trust_list().then(Vec::new),
            sub_accounts: Some(BTreeMap::new()),
            label: None,
        }
    }

    pub fn balance(&self) -> i32 {
        self.balance
    }

    pub fn additional_balance(&self) -> i64 {
        self.additional_balance
    }

    /// The whole balance, including the part beyond the standard maximum.
    pub fn total_balance(&self) -> i64 {
        i64::from(self.balance) + self.additional_balance
    }

    /// Upstream's `setBalance`: keeps the part over the standard maximum in
    /// `additionalBalance`, and pulls it back when the balance drops.
    pub fn set_balance(&mut self, mut balance: i32) {
        if balance > MAX_STANDARD_BALANCE {
            let extra = balance - MAX_STANDARD_BALANCE;
            self.additional_balance += i64::from(extra);
            balance -= extra;
        } else if balance < MAX_STANDARD_BALANCE && self.additional_balance > 0 {
            // Java's `int` subtraction wraps; keep the same arithmetic.
            let cap = MAX_STANDARD_BALANCE.wrapping_sub(balance);
            let moved = self.additional_balance.min(i64::from(cap)) as i32;
            balance = balance.wrapping_add(moved);
            self.additional_balance -= i64::from(moved);
        } else if balance == self.balance {
            return;
        }

        // A negative balance is a bug upstream; recover at zero.
        if balance < 0 {
            balance = 0;
            self.additional_balance = 0;
        }
        self.balance = balance;
    }

    /// Upstream's `deposit(Coin, count)`.
    pub fn deposit_coin(&mut self, coin: Coin, count: i32) {
        self.deposit(coin.to_spurs(count));
    }

    /// Upstream's `deposit(int)`: negative amounts are refused.
    pub fn deposit(&mut self, amount: i32) {
        if amount < 0 {
            return;
        }
        let balance = self.balance;
        let standard_capacity = MAX_STANDARD_BALANCE - balance;
        let mut amount = amount;
        if standard_capacity < amount {
            let extra = amount - standard_capacity;
            self.additional_balance += i64::from(extra);
            amount -= extra;
        }
        self.set_balance(balance + amount);
    }

    /// Upstream's `deduct(int, boolean)`: false when the account cannot cover
    /// it. `force` empties the account when it cannot cover it.
    pub fn deduct(&mut self, amount: i32, force: bool) -> bool {
        if amount < 0 {
            return false;
        }
        if self.total_balance() < i64::from(amount) {
            if force {
                self.balance = 1;
                self.additional_balance = 0;
                self.set_balance(0);
            }
            return false;
        }
        let mut amount = amount;
        if self.additional_balance > 0 && amount > 0 {
            let taken = self.additional_balance.min(i64::from(amount)) as i32;
            self.additional_balance -= i64::from(taken);
            amount -= taken;
        }
        self.set_balance(self.balance - amount);
        true
    }

    pub fn deduct_coin(&mut self, coin: Coin, amount: i32, force: bool) -> bool {
        self.deduct(coin.to_spurs(amount), force)
    }

    /// Spend `spurs` through a sub-account: the authorization must match the
    /// sub-account's ID and trust settings, the parent must hold the money and
    /// the sub-account's limit must have room. The limit is only spent when the
    /// deduction succeeds.
    pub fn spend_from_sub_account(&mut self, authorization: &Authorization, spurs: i32) -> bool {
        if spurs < 0 || self.balance() < spurs {
            return false;
        }
        let Some(sub) = self
            .sub_accounts
            .as_mut()
            .and_then(|subs| subs.get_mut(&authorization.authorization_id()))
        else {
            return false;
        };
        if !sub.is_authorized(authorization) || !sub.total_limit.spend(spurs, true) {
            return false;
        }
        sub.total_limit.spend(spurs, false);
        self.deduct(spurs, false)
    }

    pub fn max_withdrawal(&self) -> i32 {
        self.balance
    }

    /// Whether `uuid` may act on this account: its owner, or (for accounts
    /// with a trust list) a trusted player.
    pub fn is_authorized(&self, uuid: Option<u128>) -> bool {
        let Some(uuid) = uuid else {
            return false;
        };
        uuid == self.id
            || (self.kind.use_trust_list()
                && self.trust_list.as_ref().is_some_and(|l| l.contains(&uuid)))
    }

    pub fn is_authorized_by(&self, authorization: &Authorization) -> bool {
        authorization.is_human() && self.is_authorized(authorization.personal_id())
    }

    pub fn update_trust_list(&mut self, update: impl FnOnce(&mut Vec<u128>)) {
        if let Some(list) = &mut self.trust_list {
            update(list);
        }
    }

    pub fn has_sub_accounts(&self) -> bool {
        self.sub_accounts
            .as_ref()
            .is_some_and(|subs| !subs.is_empty())
    }

    pub fn sub_accounts(&self) -> Option<impl Iterator<Item = &SubAccount>> {
        self.sub_accounts.as_ref().map(|subs| subs.values())
    }

    /// Sub-accounts by label (`getAlphabetizedSubAccounts`).
    pub fn alphabetized_sub_accounts(&self) -> Vec<&SubAccount> {
        let Some(subs) = &self.sub_accounts else {
            return Vec::new();
        };
        let mut out: Vec<&SubAccount> = subs.values().collect();
        out.sort_by(|a, b| a.label.cmp(&b.label));
        out
    }

    pub fn sub_account(&self, authorization_id: u128) -> Option<&SubAccount> {
        self.sub_accounts.as_ref()?.get(&authorization_id)
    }

    /// The sub-account an authorization may use, checking its trust settings.
    pub fn authorized_sub_account(&self, authorization: &Authorization) -> Option<&SubAccount> {
        let sub = self.sub_account(authorization.authorization_id())?;
        sub.is_authorized(authorization).then_some(sub)
    }

    /// Upstream's `addSubAccount`.
    pub fn add_sub_account(&mut self, label: &str, authorization_id: u128) -> Option<u128> {
        let subs = self.sub_accounts.as_mut()?;
        let sub = SubAccount::new(label, authorization_id);
        subs.insert(authorization_id, sub);
        Some(authorization_id)
    }

    /// Upstream's `removeSubAccount`.
    pub fn remove_sub_account(&mut self, authorization_id: u128) -> Option<SubAccount> {
        self.sub_accounts.as_mut()?.remove(&authorization_id)
    }

    /// The display name: the label, else upstream looks the owner's name up
    /// (the caller supplies it), else the bank terminal's name.
    pub fn display_name(&self, owner_name: Option<&str>) -> String {
        if let Some(label) = self.label() {
            return label.to_owned();
        }
        if let Some(name) = owner_name {
            return name.to_owned();
        }
        "Bank Terminal".to_owned()
    }

    pub fn label(&self) -> Option<&str> {
        if self.kind.has_label() {
            self.label.as_deref()
        } else {
            None
        }
    }

    pub fn set_label(&mut self, label: Option<String>) {
        if self.kind.has_label() {
            self.label = label;
        }
    }

    /// Upstream's `load`.
    pub fn read(tag: &Compound) -> Option<BankAccount> {
        let id = match tag.get(&"id".into()) {
            Some(t) => tag_uuid(t)?,
            None => return None,
        };
        let kind = AccountType::read(tag);
        let mut account = BankAccount::new(id, kind);
        account.balance = int(tag, "balance");
        account.additional_balance = match tag.get(&"AdditionalBalance".into()) {
            Some(Tag::Long(v)) => *v,
            _ => 0,
        };
        if let Some(list) = &mut account.trust_list {
            list.clear();
            list.extend(uuid_list_read(tag.get(&"TrustList".into())));
        }
        if kind.has_label() {
            if let Some(Tag::String(label)) = tag.get(&"Label".into()) {
                account.label = Some(label.to_string_lossy());
            }
        } else {
            account.label = None;
        }
        if let Some(subs) = &mut account.sub_accounts {
            subs.clear();
            if let Some(Tag::List(entries)) = tag.get(&"SubAccounts".into()) {
                for entry in entries {
                    if let Tag::Compound(entry) = entry {
                        let sub = SubAccount::read(entry);
                        subs.insert(sub.authorization_id, sub);
                    }
                }
            }
        }
        Some(account)
    }

    /// Upstream's `save`.
    pub fn write(&self, tag: &mut Compound) {
        tag.insert("id".into(), uuid_tag(self.id));
        self.kind.write(tag);
        tag.insert("balance".into(), Tag::Int(self.balance));
        if self.additional_balance > 0 {
            tag.insert(
                "AdditionalBalance".into(),
                Tag::Long(self.additional_balance),
            );
        }
        if let Some(list) = &self.trust_list {
            tag.insert("TrustList".into(), uuid_list_write(list));
        }
        if let Some(label) = self.label() {
            tag.insert("Label".into(), Tag::String(label.into()));
        }
        if let Some(subs) = &self.sub_accounts {
            let entries: Vec<Tag> = subs
                .values()
                .map(|sub| Tag::Compound(sub.write()))
                .collect();
            tag.insert("SubAccounts".into(), Tag::List(entries));
        }
    }
}

/// A UUID as Java's `CompoundTag.putUUID` writes it: four big-endian ints.
pub fn uuid_tag(id: u128) -> Tag {
    let bytes = id.to_be_bytes();
    let ints: Vec<i32> = bytes
        .chunks_exact(4)
        .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    Tag::IntArray(ints)
}

/// An IntArray UUID back to a u128.
pub fn tag_uuid(tag: &Tag) -> Option<u128> {
    let Tag::IntArray(ints) = tag else {
        return None;
    };
    if ints.len() != 4 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (chunk, int) in bytes.chunks_exact_mut(4).zip(ints) {
        chunk.copy_from_slice(&int.to_be_bytes());
    }
    Some(u128::from_be_bytes(bytes))
}

fn uuid(tag: &Compound, key: &str) -> u128 {
    tag.get(&key.into())
        .and_then(tag_uuid)
        .unwrap_or(0)
}

fn text(tag: &Compound, key: &str) -> String {
    match tag.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn int(tag: &Compound, key: &str) -> i32 {
    match tag.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u128 = 1;
    const YOU: u128 = 2;

    #[test]
    fn deposit_and_deduct_convert_coins_to_spurs() {
        let mut account = BankAccount::new(ME, AccountType::Player);
        account.deposit_coin(Coin::Cog, 2);
        assert_eq!(account.balance(), 128);
        assert!(account.deduct_coin(Coin::Bevel, 1, false));
        assert_eq!(account.balance(), 120);
        assert!(!account.deduct(121, false));
        assert_eq!(account.balance(), 120);
    }

    #[test]
    fn a_negative_deposit_or_deduction_changes_nothing() {
        let mut account = BankAccount::new(ME, AccountType::Player);
        account.deposit(10);
        account.deposit(-5);
        assert_eq!(account.balance(), 10);
        assert!(!account.deduct(-5, false));
        assert_eq!(account.balance(), 10);
    }

    #[test]
    fn a_balance_over_the_standard_maximum_is_kept_as_additional() {
        let mut account = BankAccount::new(ME, AccountType::Player);
        account.deposit(MAX_STANDARD_BALANCE);
        account.deposit(100);
        assert_eq!(account.balance(), MAX_STANDARD_BALANCE);
        assert_eq!(account.additional_balance(), 100);
        assert_eq!(account.total_balance(), i64::from(MAX_STANDARD_BALANCE) + 100);

        // Spending pulls the hidden part back into the visible balance.
        assert!(account.deduct(50, false));
        assert_eq!(account.additional_balance(), 50);
        assert_eq!(account.balance(), MAX_STANDARD_BALANCE);

        // And a big spend takes from the additional part first.
        assert!(account.deduct(MAX_STANDARD_BALANCE, false));
        assert_eq!(account.additional_balance(), 0);
        assert_eq!(account.balance(), 50);
    }

    #[test]
    fn forced_deduction_empties_an_account_that_cannot_cover_it() {
        let mut account = BankAccount::new(ME, AccountType::Player);
        account.deposit(10);
        assert!(!account.deduct(11, true));
        assert_eq!(account.balance(), 0);
        assert_eq!(account.additional_balance(), 0);
    }

    #[test]
    fn trust_list_authorizes_on_blaze_banker_accounts_only() {
        let mut banker = BankAccount::new(ME, AccountType::BlazeBanker);
        assert!(!banker.is_authorized(Some(YOU)));
        banker.update_trust_list(|list| list.push(YOU));
        assert!(banker.is_authorized(Some(YOU)));
        assert!(banker.is_authorized(Some(ME)));
        assert!(!banker.is_authorized(None));

        let player = BankAccount::new(ME, AccountType::Player);
        assert!(!player.is_authorized(Some(YOU)));
    }

    #[test]
    fn an_account_round_trips_through_nbt() {
        let mut account = BankAccount::new(ME, AccountType::BlazeBanker);
        account.deposit(4096 + 77);
        account.set_label(Some("Vault".into()));
        account.update_trust_list(|l| l.push(YOU));
        account.add_sub_account("Allowance", 9);

        let mut tag = Compound::new();
        account.write(&mut tag);
        let read = BankAccount::read(&tag).unwrap();
        assert_eq!(read, account);
        assert_eq!(read.label(), Some("Vault"));
        assert_eq!(read.sub_accounts().unwrap().count(), 1);
    }

    #[test]
    fn an_account_without_an_id_is_dropped() {
        let mut tag = Compound::new();
        tag.insert("balance".into(), Tag::Int(5));
        assert_eq!(BankAccount::read(&tag), None);
    }

    #[test]
    fn a_player_account_has_no_label_or_trust_list() {
        let mut account = BankAccount::new(ME, AccountType::Player);
        account.set_label(Some("nope".into()));
        assert_eq!(account.label(), None);
        let mut tag = Compound::new();
        account.write(&mut tag);
        assert!(tag.get(&"Label".into()).is_none());
        assert!(tag.get(&"TrustList".into()).is_none());
    }

    #[test]
    fn limit_spending_counts_only_when_a_limit_is_set() {
        let mut limit = Limit::new(Some(100));
        assert!(limit.spend(60, false));
        assert!(limit.spend(50, false) == false);
        assert!(limit.spend(40, true));
        assert_eq!(limit.spent(), 60);
        assert!(limit.spend(40, false));
        assert_eq!(limit.spent(), 100);
        assert!(!limit.spend(-1, false));

        let mut unlimited = Limit::new(None);
        assert!(unlimited.spend(1_000_000, false));
        assert_eq!(unlimited.spent(), 0);
        unlimited.set_limit(Some(5), true);
        assert_eq!(unlimited.spent(), 0);
        assert!(!unlimited.spend(6, false));
    }

    #[test]
    fn a_limit_round_trips_through_nbt() {
        let mut limit = Limit::new(Some(1234));
        limit.spend(34, false);
        let read = Limit::read(&limit.write());
        assert_eq!(read, limit);
    }

    #[test]
    fn sub_account_authorization_follows_its_mode() {
        let mut sub = SubAccount::new("Spending", 5);
        let player = Authorization::Player {
            personal_id: Some(YOU),
            authorization_id: 5,
        };
        // Trusted players: nobody is trusted yet.
        assert!(!sub.is_authorized(&player));
        sub.trust_list.push(YOU);
        assert!(sub.is_authorized(&player));

        // A different authorization ID never matches.
        let other = Authorization::Player {
            personal_id: Some(YOU),
            authorization_id: 6,
        };
        assert!(!sub.is_authorized(&other));

        // Trusted automation refuses humans, anybody accepts all.
        // Trusted automation accepts any trusted personal ID, human or not.
        sub.authorization_type = AuthorizationType::TrustedAutomation;
        assert!(sub.is_authorized(&player));
        let automation = Authorization::Automation {
            personal_id: Some(YOU),
            authorization_id: 5,
        };
        assert!(sub.is_authorized(&automation));
        sub.authorization_type = AuthorizationType::Anybody;
        assert!(sub.is_authorized(&Authorization::Anonymous {
            authorization_id: 5
        }));
    }

    #[test]
    fn a_sub_account_spends_only_within_its_limit() {
        let mut sub = SubAccount::new("Spending", 5);
        sub.total_limit = Limit::new(Some(100));
        assert_eq!(sub.max_withdrawal(1000), 100);
        assert_eq!(sub.max_withdrawal(40), 40);
        assert!(sub.total_limit.spend(90, false));
        assert_eq!(sub.max_withdrawal(1000), 10);
    }

    #[test]
    fn a_sub_account_round_trips_through_nbt() {
        let mut sub = SubAccount::new("Allowance", 7);
        sub.authorization_type = AuthorizationType::Anybody;
        sub.trust_list.push(YOU);
        sub.total_limit = Limit::new(Some(500));
        let read = SubAccount::read(&sub.write());
        assert_eq!(read, sub);
    }

    #[test]
    fn authorization_types_deserialize_like_upstream() {
        assert_eq!(
            AuthorizationType::deserialize("ANYBODY"),
            AuthorizationType::Anybody
        );
        assert_eq!(
            AuthorizationType::deserialize("trusted_automation"),
            AuthorizationType::TrustedAutomation
        );
        assert_eq!(
            AuthorizationType::deserialize("garbage"),
            AuthorizationType::TrustedPlayers
        );
        assert_eq!(
            AuthorizationType::deserialize(""),
            AuthorizationType::TrustedPlayers
        );
    }

    #[test]
    fn uuids_round_trip_as_java_int_arrays() {
        let id = 0x1234_5678_9abc_def0_1122_3344_5566_7788u128;
        let tag = uuid_tag(id);
        assert!(matches!(&tag, Tag::IntArray(v) if v.len() == 4));
        assert_eq!(tag_uuid(&tag), Some(id));
        assert_eq!(tag_uuid(&Tag::Int(1)), None);
        assert_eq!(tag_uuid(&Tag::IntArray(vec![1, 2, 3])), None);
    }

    #[test]
    fn a_sub_account_spends_only_what_its_authorization_and_limit_allow() {
        let mut account = BankAccount::new(ME, AccountType::Player);
        account.deposit(1000);
        account.add_sub_account("Spending", 5);
        let auth = Authorization::Player {
            personal_id: Some(YOU),
            authorization_id: 5,
        };
        // Not on the sub-account's trust list yet.
        assert!(!account.spend_from_sub_account(&auth, 100));
        if let Some(subs) = &mut account.sub_accounts {
            subs.get_mut(&5).unwrap().trust_list.push(YOU);
            subs.get_mut(&5).unwrap().total_limit = Limit::new(Some(150));
        }
        assert!(account.spend_from_sub_account(&auth, 100));
        assert_eq!(account.balance(), 900);
        // The limit has 50 left.
        assert!(!account.spend_from_sub_account(&auth, 100));
        assert!(account.spend_from_sub_account(&auth, 50));
        assert_eq!(account.balance(), 850);
        // Over the balance is refused even under the limit.
        if let Some(subs) = &mut account.sub_accounts {
            subs.get_mut(&5).unwrap().total_limit = Limit::new(None);
        }
        assert!(!account.spend_from_sub_account(&auth, 1000));
        assert_eq!(account.balance(), 850);
    }

    #[test]
    fn account_type_reads_unknown_names_as_player() {
        let mut tag = Compound::new();
        tag.insert("AccountType".into(), Tag::String("BLAZE_BANKER".into()));
        assert_eq!(AccountType::read(&tag), AccountType::BlazeBanker);
        tag.insert("AccountType".into(), Tag::String("??".into()));
        assert_eq!(AccountType::read(&tag), AccountType::Player);
        assert_eq!(AccountType::read(&Compound::new()), AccountType::Player);
    }
}
