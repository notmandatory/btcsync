// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::db::AccountDb;
use crate::account::types::{Account, AccountEntry, AccountId, AccountNumber};
use redb::Database;
use rust_decimal::Decimal;

pub mod cli;
mod db;
pub mod types;

pub(super) struct AccountService<'db>(AccountDb<'db>);

impl<'db> AccountService<'db> {
    pub fn new(db: &'db Database) -> Self {
        AccountService(AccountDb::new(db))
    }

    pub fn insert_account(&self, account: &Account) {
        self.0.insert_account(account)
    }

    pub fn get_account(&self, account_id: &AccountId) -> Option<Account> {
        self.0.get_account(account_id)
    }

    pub fn get_account_by_number(&self, number: &AccountNumber) -> Option<Account> {
        self.0.get_account_by_number(number)
    }

    pub fn get_accounts(&self) -> Vec<Account> {
        self.0.get_accounts()
    }

    pub fn insert_entries(&self, entries: &Vec<AccountEntry>) {
        // TODO verify entries are balanced
        let balance: Decimal = entries.iter().map(|e| e.amount()).sum();
        assert!(balance.is_zero());
        self.0.insert_entries(entries)
    }

    pub fn get_entries(&self) -> Vec<AccountEntry> {
        self.0.get_entries()
    }

    pub fn get_account_entries(&self, account_id: AccountId) -> Vec<AccountEntry> {
        self.0.get_account_entries(account_id)
    }
}
