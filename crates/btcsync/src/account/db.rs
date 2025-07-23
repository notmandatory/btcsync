// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::{Account, AccountEntry, AccountEntryId, AccountId, AccountNumber};
use redb::{Database, MultimapTableDefinition, ReadableTable, TableDefinition};
use std::sync::Arc;

const ACCOUNT_ID_TABLE: TableDefinition<AccountId, Account> =
    TableDefinition::new("account_id_table");

const ACCOUNT_NUMBER_TABLE: TableDefinition<AccountNumber, AccountId> =
    TableDefinition::new("account_number_table");

const ENTRY_ID_TABLE: TableDefinition<AccountEntryId, AccountEntry> =
    TableDefinition::new("entry_id_table");

const ENTRY_ACCOUNT_TABLE: MultimapTableDefinition<AccountId, AccountEntryId> =
    MultimapTableDefinition::new("entry_account_table");

pub(super) struct AccountDb(Arc<Database>);

impl AccountDb {
    pub fn new(db: Arc<Database>) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(ACCOUNT_ID_TABLE)
                .expect("failed to open account id table for write");
            write_tx
                .open_table(ACCOUNT_NUMBER_TABLE)
                .expect("failed to open account number table for write");
            write_tx
                .open_multimap_table(ENTRY_ACCOUNT_TABLE)
                .expect("failed to open account entry table for write");
            write_tx
                .open_table(ENTRY_ID_TABLE)
                .expect("failed to open entry id table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        AccountDb(db)
    }

    // insert new or update existing account
    pub fn insert_account(&self, account: &Account) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let account_id = account.id();
            let mut account_id_table = write_tx
                .open_table(ACCOUNT_ID_TABLE)
                .expect("failed to open account id table");
            let mut account_number_table = write_tx
                .open_table(ACCOUNT_NUMBER_TABLE)
                .expect("failed to open account id table");
            let found = account_id_table
                .insert(account_id, account)
                .expect("failed to insert new account")
                .map(|i| i.value());
            if let Some(account) = &found {
                account_number_table
                    .remove(account.number())
                    .expect("failed to remove account number");
            }
            // re-insert account number associated with updated account
            let found = account_number_table
                .insert(account.number(), account.id())
                .expect("failed to insert account number");
            // TODO should throw error if account number is found so already used
            assert!(found.is_none(), "account number already exists");
        };
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
    }

    pub fn get_account(&self, account_id: &AccountId) -> Option<Account> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let account_id_table = read_tx
            .open_table(ACCOUNT_ID_TABLE)
            .expect("failed to open account id table");
        account_id_table
            .get(account_id)
            .expect("failed to get invoice id")
            .map(|invoice| invoice.value())
    }

    pub fn get_account_by_number(&self, number: &AccountNumber) -> Option<Account> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let account_id_table = read_tx
            .open_table(ACCOUNT_ID_TABLE)
            .expect("failed to open account id table");
        let account_number_table = read_tx
            .open_table(ACCOUNT_NUMBER_TABLE)
            .expect("failed to open account number table");
        let account_id = account_number_table
            .get(number)
            .expect("failed to get account id by number")
            .map(|a| a.value());
        account_id.and_then(|id| {
            account_id_table
                .get(id)
                .expect("failed to get invoice id")
                .map(|account| account.value())
        })
    }

    pub fn get_accounts(&self) -> Vec<Account> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let account_id_table = read_tx
            .open_table(ACCOUNT_ID_TABLE)
            .expect("failed to open account id table");
        let mut accounts = account_id_table
            .iter()
            .expect("failed to get account range")
            .map(|a| a.expect("failed to get account").1.value())
            .collect::<Vec<_>>();
        accounts.sort_by_key(|a| a.number());
        accounts
    }

    // insert new entries, fail if entry already exists
    pub fn insert_entries(&self, entries: &Vec<AccountEntry>) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            for entry in entries {
                let entry_id = entry.id();
                let mut entry_id_table = write_tx
                    .open_table(ENTRY_ID_TABLE)
                    .expect("failed to open entry id table");
                let mut entry_account_table = write_tx
                    .open_multimap_table(ENTRY_ACCOUNT_TABLE)
                    .expect("failed to open entry account table");
                let found = entry_id_table
                    .insert(entry_id, entry)
                    .expect("failed to insert entry")
                    .map(|e| e.value());
                assert!(
                    found.is_none(),
                    "entry already exists and can not be changed"
                );
                // insert entry reference tables
                let found = entry_account_table
                    .insert(entry.account_id(), entry.id())
                    .expect("failed to insert account id -> entry id");
                assert!(!found, "account id -> entry id should not already exist");
            }
        };
        write_tx
            .commit()
            .expect("failed to commit new entry transaction");
    }

    // TODO should take a date range
    pub fn get_entries(&self) -> Vec<AccountEntry> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let entry_id_table = read_tx
            .open_table(ENTRY_ID_TABLE)
            .expect("failed to open entry id table");
        entry_id_table
            .iter()
            .expect("failed to get entry range")
            .map(|a| a.expect("failed to get entry").1.value())
            .collect::<Vec<_>>()
    }

    // TODO should take a date range
    pub fn get_account_entries(&self, account_id: AccountId) -> Vec<AccountEntry> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let entry_id_table = read_tx
            .open_table(ENTRY_ID_TABLE)
            .expect("failed to open entry id table");
        let entry_account_table = read_tx
            .open_multimap_table(ENTRY_ACCOUNT_TABLE)
            .expect("failed to open entry account table");
        entry_account_table
            .get(account_id)
            .expect("failed to get account entries")
            .map(|e| e.expect("failed to get entry").value())
            .map(|e| {
                entry_id_table
                    .get(e)
                    .expect("failed to get entry id")
                    .expect("entry id should exist")
                    .value()
            })
            .collect::<Vec<_>>()
    }
}
