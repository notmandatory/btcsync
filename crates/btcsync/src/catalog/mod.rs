// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::AccountId;
use crate::catalog::db::CatalogDb;
use crate::catalog::types::{CatalogItem, CatalogItemId};
use nostr_sdk::PublicKey;
use redb::Database;

pub mod cli;
mod db;
pub mod types;

pub(super) struct CatalogService<'db>(CatalogDb<'db>);

impl<'db> CatalogService<'db> {
    pub fn new(db: &'db Database) -> Self {
        CatalogService(CatalogDb::new(db))
    }

    pub fn insert_item(&self, item: &CatalogItem) {
        self.0.insert_item(item);
    }

    pub fn set_item_account(
        &self,
        seller_npub: &PublicKey,
        item_id: &CatalogItemId,
        account_id: &AccountId,
    ) {
        self.0.set_item_account(seller_npub, item_id, account_id);
    }

    pub fn get_items(&self, seller_npub: &PublicKey) -> Vec<CatalogItem> {
        self.0.get_items(seller_npub)
    }

    pub fn get_item_account(
        &self,
        seller_npub: &PublicKey,
        item_id: &CatalogItemId,
    ) -> Option<AccountId> {
        self.0.get_item_account(seller_npub, item_id)
    }
}
