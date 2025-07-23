// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::AccountId;
use crate::catalog::types::{CatalogItem, CatalogItemId};
use crate::contact::db::NPubBytes;
use nostr_sdk::PublicKey;
use redb::{Database, TableDefinition};
use std::sync::Arc;

// catalog items sold by contacts
const CATALOG_ITEM_ID_TABLE: TableDefinition<(NPubBytes, CatalogItemId), CatalogItem> =
    TableDefinition::new("catalog_item_id_table");

// catalog item accounts
const CATALOG_ITEM_ACCOUNT_TABLE: TableDefinition<(NPubBytes, CatalogItemId), AccountId> =
    TableDefinition::new("catalog_item_account_table");

pub(super) struct CatalogDb(Arc<Database>);

impl CatalogDb {
    pub fn new(db: Arc<Database>) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(CATALOG_ITEM_ID_TABLE)
                .expect("failed to open catalog item id table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        CatalogDb(db)
    }

    // insert new or update existing catalog item
    pub fn insert_item(&self, item: &CatalogItem) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let seller_npub = item.seller_npub();
            let item_id = item.id();
            let mut item_id_table = write_tx
                .open_table(CATALOG_ITEM_ID_TABLE)
                .expect("failed to open catalog item id table");
            let _found = item_id_table
                .insert((seller_npub.to_bytes(), item_id), item)
                .expect("failed to insert new catalog item")
                .map(|i| i.value());
        };
        write_tx
            .commit()
            .expect("failed to commit insert catalog item transaction");
    }

    pub fn set_item_account(
        &self,
        seller_npub: &PublicKey,
        item_id: &CatalogItemId,
        account_id: &AccountId,
    ) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let mut item_account_table = write_tx
                .open_table(CATALOG_ITEM_ACCOUNT_TABLE)
                .expect("failed to open catalog item account table");
            let _found = item_account_table
                .insert((seller_npub.to_bytes(), *item_id), account_id)
                .expect("failed to insert new catalog item account");
        }
        write_tx
            .commit()
            .expect("failed to commit insert catalog item transaction");
    }

    pub fn get_items(&self, seller_npub: &PublicKey) -> Vec<CatalogItem> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let item_id_table = read_tx
            .open_table(CATALOG_ITEM_ID_TABLE)
            .expect("failed to open catalog item id table");
        item_id_table
            .range(
                (seller_npub.to_bytes(), CatalogItemId::min())
                    ..=(seller_npub.to_bytes(), CatalogItemId::max()),
            )
            .expect("failed to get invoice id")
            .map(|item_id_res| item_id_res.expect("failed to get item id"))
            .map(|(_catalog_item_ag, item_ag)| item_ag.value())
            .collect::<Vec<_>>()
    }

    pub fn get_item_account(
        &self,
        seller_npub: &PublicKey,
        item_id: &CatalogItemId,
    ) -> Option<AccountId> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let item_account_table = read_tx
            .open_table(CATALOG_ITEM_ACCOUNT_TABLE)
            .expect("failed to open catalog item account table");
        item_account_table
            .get((seller_npub.clone().to_bytes(), *item_id))
            .expect("failed to get account from catalog item account")
            .map(|a| a.value())
    }
}
