// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::{Account, AccountId, AccountNumber, Entry, EntryId};
use redb::{Database, MultimapTableDefinition, TableDefinition};

const ACCOUNT_ID_TABLE: TableDefinition<AccountId, Account> =
    TableDefinition::new("account_id_table");

const ACCOUNT_NUMBER_TABLE: TableDefinition<AccountNumber, AccountId> =
    TableDefinition::new("account_number_table");

const ACCOUNT_ENTRY_TABLE: MultimapTableDefinition<AccountId, EntryId> =
    MultimapTableDefinition::new("account_entry_table");

const ENTRY_ID_TABLE: TableDefinition<EntryId, Entry> = TableDefinition::new("entry_id_table");

pub(super) struct AccountDb<'db>(&'db Database);

impl<'db> AccountDb<'db> {
    pub fn new(db: &'db Database) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(ACCOUNT_ID_TABLE)
                .expect("failed to open account id table for write");
            write_tx
                .open_multimap_table(ACCOUNT_ENTRY_TABLE)
                .expect("failed to open account entry table for write");
            write_tx
                .open_table(ENTRY_ID_TABLE)
                .expect("failed to open entry id table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        AccountDb(db)
    }

    // insert new or update existing account
    fn insert_account(&self, account: &Account) {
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

    fn get_account(&self, account_id: AccountId) -> Option<Account> {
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

    fn get_account_by_number(&self, number: &AccountNumber) -> Option<Account> {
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
}
