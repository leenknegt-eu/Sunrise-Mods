//! The world's bank accounts, ported from upstream's `GlobalBankManager` and
//! `BankSavedData`: one account map saved with the overworld's data.

use crate::account::{AccountType, BankAccount};
use crate::saved;
use mod_api::{Compound, Registrar, ServerHost, Tag};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The saved-data id: upstream's `numismatics_bank` data storage name.
pub const DATA_ID: &str = "numismatics:bank";

#[derive(Default)]
pub struct Bank {
    accounts: BTreeMap<u128, BankAccount>,
}

impl Bank {
    pub fn accounts(&self) -> &BTreeMap<u128, BankAccount> {
        &self.accounts
    }

    pub fn get(&self, id: u128) -> Option<&BankAccount> {
        self.accounts.get(&id)
    }

    pub fn get_mut(&mut self, id: u128) -> Option<&mut BankAccount> {
        self.accounts.get_mut(&id)
    }

    /// `GlobalBankManager.getOrCreateAccount`: an existing account, or a new
    /// one with the starter coins for a player account.
    pub fn get_or_create(&mut self, id: u128, kind: AccountType) -> &mut BankAccount {
        self.accounts.entry(id).or_insert_with(|| {
            let mut account = BankAccount::new(id, kind);
            if kind == AccountType::Player {
                for (coin, count) in crate::config::starter_coins() {
                    if count > 0 {
                        account.deposit_coin(coin, count);
                    }
                }
            }
            account
        })
    }

    #[allow(dead_code)] // Used by tests; the machines call get_or_create.
    pub fn insert(&mut self, account: BankAccount) {
        self.accounts.insert(account.id, account);
    }

    pub fn remove(&mut self, id: u128) -> Option<BankAccount> {
        self.accounts.remove(&id)
    }

    pub fn clear(&mut self) {
        self.accounts.clear();
    }

    /// Upstream's `BankSavedData.save`: the accounts under `Accounts`.
    pub fn write(&self) -> Compound {
        let accounts: Vec<Tag> = self
            .accounts
            .values()
            .map(|account| {
                let mut tag = Compound::new();
                account.write(&mut tag);
                Tag::Compound(tag)
            })
            .collect();
        Compound::from([("Accounts".into(), Tag::List(accounts))])
    }

    /// Upstream's `BankSavedData.load`.
    pub fn read(data: &Compound) -> Bank {
        let mut bank = Bank::default();
        if let Some(Tag::List(accounts)) = data.get(&"Accounts".into()) {
            for entry in accounts {
                if let Tag::Compound(tag) = entry
                    && let Some(account) = BankAccount::read(tag)
                {
                    bank.accounts.insert(account.id, account);
                }
            }
        }
        bank
    }
}

/// The process-wide bank, shared by commands, block entities and menus.
static BANK: OnceLock<Mutex<Bank>> = OnceLock::new();

fn state() -> &'static Mutex<Bank> {
    BANK.get_or_init(|| Mutex::new(Bank::default()))
}

fn lock() -> MutexGuard<'static, Bank> {
    state().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Run `f` with the bank locked. Do no host call inside `f`: other code may
/// take the same lock while a level ticks.
pub fn with<R>(f: impl FnOnce(&mut Bank) -> R) -> R {
    f(&mut lock())
}

/// A read-only copy of an account.
pub fn get(id: u128) -> Option<BankAccount> {
    with(|bank| bank.get(id).cloned())
}

/// Get or create an account and change it in place.
pub fn update<R>(id: u128, kind: AccountType, f: impl FnOnce(&mut BankAccount) -> R) -> R {
    with(|bank| f(bank.get_or_create(id, kind)))
}

/// Register the saved-data attachment.
pub fn register(r: &mut dyn Registrar) {
    saved::register(r, DATA_ID);
}

/// For `level_load`: reads the accounts as the overworld opens.
pub fn open(host: &mut dyn ServerHost, dimension: &str) {
    saved::open(host, dimension, |data| {
        let bank = Bank::read(data);
        *lock() = bank;
    });
}

/// For `world_saved`: writes the accounts beside the saved world.
pub fn save(host: &dyn ServerHost) {
    saved::save(host, || lock().write());
}

/// For `server_stopping`: the next world is read again.
pub fn forget() {
    saved::forget();
    lock().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::AccountType;

    #[test]
    fn the_bank_round_trips_through_its_saved_data() {
        let mut bank = Bank::default();
        let mut account = BankAccount::new(7, AccountType::Player);
        account.deposit(1234);
        bank.insert(account);
        let mut banker = BankAccount::new(9, AccountType::BlazeBanker);
        banker.set_label(Some("Vault".into()));
        bank.insert(banker);

        let data = bank.write();
        let read = Bank::read(&data);
        assert_eq!(read.accounts().len(), 2);
        assert_eq!(read.get(7).unwrap().balance(), 1234);
        assert_eq!(read.get(9).unwrap().label(), Some("Vault"));
        assert_eq!(read.get(3), None);
    }

    #[test]
    fn a_new_player_account_gets_the_starter_coins() {
        let mut bank = Bank::default();
        // The port's defaults are all zero, as upstream's server config.
        let account = bank.get_or_create(1, AccountType::Player);
        assert_eq!(account.balance(), 0);
        // Creating it again returns the same account, not a fresh one.
        bank.get_or_create(1, AccountType::Player).deposit(8);
        assert_eq!(bank.get(1).unwrap().balance(), 8);
    }

    #[test]
    fn unknown_entries_are_skipped_on_load() {
        let data = Compound::from([(
            "Accounts".into(),
            Tag::List(vec![
                Tag::Compound(Compound::new()),
                Tag::Int(4),
                Tag::Compound({
                    let mut c = Compound::new();
                    BankAccount::new(5, AccountType::Player).write(&mut c);
                    c
                }),
            ]),
        )]);
        let bank = Bank::read(&data);
        assert_eq!(bank.accounts().len(), 1);
        assert!(bank.get(5).is_some());
    }
}
