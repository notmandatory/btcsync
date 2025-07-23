// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::{AccountEntry, AccountEntryId};
use crate::contact::db::NPubBytes;
use crate::invoice::types::{Invoice, InvoiceId};
use bdk_wallet::bitcoin::Address;
use nostr_sdk::PublicKey;
use redb::{Database, ReadableTable, TableDefinition};
use std::sync::Arc;

// invoice ulid -> invoice
const AP_INVOICE_ID_TABLE: TableDefinition<(NPubBytes, InvoiceId), Invoice> =
    TableDefinition::new("ap_invoice_id_table");

// address -> seller, number
const AP_INVOICE_BTC_ADDRESS_TABLE: TableDefinition<String, (NPubBytes, InvoiceId)> =
    TableDefinition::new("ap_invoice_btc_address_table");

// seller, number -> invoice
const AR_INVOICE_ID_TABLE: TableDefinition<(NPubBytes, InvoiceId), Invoice> =
    TableDefinition::new("ar_invoice_id_table");

// address -> seller, number
const AR_INVOICE_BTC_ADDRESS_TABLE: TableDefinition<String, (NPubBytes, InvoiceId)> =
    TableDefinition::new("ar_invoice_btc_address_table");

// account entry id -> ap invoice id
const ACCOUNT_ENTRY_AP_INVOICE_TABLE: TableDefinition<AccountEntryId, (NPubBytes, InvoiceId)> =
    TableDefinition::new("account_entry_ap_invoice_table");

// account entry id -> ap invoice id
const ACCOUNT_ENTRY_AR_INVOICE_TABLE: TableDefinition<AccountEntryId, (NPubBytes, InvoiceId)> =
    TableDefinition::new("account_entry_ar_invoice_table");

pub(super) struct InvoiceDb(Arc<Database>);

impl InvoiceDb {
    pub fn new(db: Arc<Database>) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(AP_INVOICE_ID_TABLE)
                .expect("failed to open ap invoice id table for write");
            write_tx
                .open_table(AP_INVOICE_BTC_ADDRESS_TABLE)
                .expect("failed to open ap invoice btc address table for write");
            write_tx
                .open_table(AR_INVOICE_ID_TABLE)
                .expect("failed to open ar invoice id table for write");
            write_tx
                .open_table(AR_INVOICE_BTC_ADDRESS_TABLE)
                .expect("failed to open ar invoice btc address table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        InvoiceDb(db)
    }

    // insert new or update existing invoice, also insert or update related addresses
    fn insert_invoice(
        &self,
        invoice: &Invoice,
        invoice_id_table: TableDefinition<(NPubBytes, InvoiceId), Invoice>,
        invoice_btc_address_table: TableDefinition<String, (NPubBytes, InvoiceId)>,
    ) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let seller_id = invoice.seller_npub();
            let invoice_id = invoice.id();
            let mut invoice_id_table = write_tx
                .open_table(invoice_id_table)
                .expect("failed to open invoice id table");
            let found = invoice_id_table
                .insert((seller_id.to_bytes(), invoice_id), invoice)
                .expect("failed to insert new invoice")
                .map(|i| i.value());
            let mut invoice_btc_address_table = write_tx
                .open_table(invoice_btc_address_table)
                .expect("failed to open invoice btc address table");
            // remove original found btc addresses
            if let Some(found) = &found {
                let found_addresses = found.addresses();
                found_addresses.iter().cloned().for_each(|address| {
                    invoice_btc_address_table
                        .remove(address.to_string())
                        .expect("failed to remove invoice btc address");
                });
            }
            // re-insert btc addresses associated with updated invoice
            let addresses = invoice.addresses();
            addresses.iter().cloned().for_each(|address| {
                invoice_btc_address_table
                    // TODO check addresses match configured network
                    .insert(&address.to_string(), (seller_id.to_bytes(), invoice_id))
                    .expect("failed to insert invoice btc address");
            });
        }
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
    }

    fn get_invoice(
        &self,
        seller_npub: PublicKey,
        invoice_id: InvoiceId,
        invoice_id_table: TableDefinition<(NPubBytes, InvoiceId), Invoice>,
    ) -> Option<Invoice> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let invoice_id_table = read_tx
            .open_table(invoice_id_table)
            .expect("failed to open invoice id table");
        invoice_id_table
            .get((seller_npub.to_bytes(), invoice_id))
            .expect("failed to get invoice id")
            .map(|invoice| invoice.value())
    }

    fn get_invoice_by_address(
        &self,
        address: &Address,
        invoice_id_table: TableDefinition<(NPubBytes, InvoiceId), Invoice>,
        invoice_btc_address_table: TableDefinition<String, (NPubBytes, InvoiceId)>,
    ) -> Option<Invoice> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let invoice_id_table = read_tx
            .open_table(invoice_id_table)
            .expect("failed to open invoice id table");
        let invoice_btc_address_table = read_tx
            .open_table(invoice_btc_address_table)
            .expect("failed to open invoice btc address table");
        let invoice_id = invoice_btc_address_table
            .get(address.to_string())
            .expect("failed to get invoice id by address")
            .map(|a| a.value());
        invoice_id.and_then(|id| {
            invoice_id_table
                .get(id)
                .expect("failed to get invoice id")
                .map(|invoice| invoice.value())
        })
    }

    pub fn insert_ap_invoice(&self, invoice: &Invoice) {
        self.insert_invoice(invoice, AP_INVOICE_ID_TABLE, AP_INVOICE_BTC_ADDRESS_TABLE);
    }

    fn get_invoices(
        &self,
        invoice_id_table: TableDefinition<(NPubBytes, InvoiceId), Invoice>,
    ) -> Vec<Invoice> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let invoice_id_table = read_tx
            .open_table(invoice_id_table)
            .expect("failed to open invoice id table");
        invoice_id_table
            .iter()
            .expect("failed to get ap invoice iter")
            .map(|res| res.expect("failed to get invoice"))
            .map(|(key_ag, invoice_ag)| (key_ag.value(), invoice_ag.value()))
            .map(|(_invoice_id, invoice)| invoice)
            .collect::<Vec<_>>()
    }

    pub fn get_ap_invoices(&self) -> Vec<Invoice> {
        self.get_invoices(AP_INVOICE_ID_TABLE)
    }

    pub fn get_ar_invoices(&self) -> Vec<Invoice> {
        self.get_invoices(AR_INVOICE_ID_TABLE)
    }

    pub fn get_ap_invoice(&self, seller_npub: PublicKey, invoice_id: InvoiceId) -> Option<Invoice> {
        self.get_invoice(seller_npub, invoice_id, AP_INVOICE_ID_TABLE)
    }

    pub fn get_ap_invoice_by_address(&self, address: &Address) -> Option<Invoice> {
        self.get_invoice_by_address(address, AP_INVOICE_ID_TABLE, AP_INVOICE_BTC_ADDRESS_TABLE)
    }

    pub fn insert_ar_invoice(&self, invoice: &Invoice) {
        self.insert_invoice(invoice, AR_INVOICE_ID_TABLE, AR_INVOICE_BTC_ADDRESS_TABLE);
    }

    pub fn get_ar_invoice(&self, seller_npub: PublicKey, invoice_id: InvoiceId) -> Option<Invoice> {
        self.get_invoice(seller_npub, invoice_id, AR_INVOICE_ID_TABLE)
    }

    pub fn get_ar_invoice_by_address(&self, address: &Address) -> Option<Invoice> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let ar_invoice_id_table = read_tx
            .open_table(AR_INVOICE_ID_TABLE)
            .expect("failed to open invoice id table");
        let ar_invoice_btc_address_table = read_tx
            .open_table(AR_INVOICE_BTC_ADDRESS_TABLE)
            .expect("failed to open invoice btc address table");
        let invoice_id = ar_invoice_btc_address_table
            .get(address.to_string())
            .expect("failed to get ar invoice id by address")
            .map(|a| a.value());
        invoice_id.and_then(|id| {
            ar_invoice_id_table
                .get(id)
                .expect("failed to get ar invoice id")
                .map(|invoice| invoice.value())
        })
    }

    pub fn insert_ar_invoice_account_entries(
        &self,
        invoice: &Invoice,
        entries: &Vec<AccountEntry>,
    ) {
        self.insert_invoice_account_entries(invoice, entries, ACCOUNT_ENTRY_AR_INVOICE_TABLE);
    }

    pub fn insert_ap_invoice_account_entries(
        &self,
        invoice: &Invoice,
        entries: &Vec<AccountEntry>,
    ) {
        self.insert_invoice_account_entries(invoice, entries, ACCOUNT_ENTRY_AP_INVOICE_TABLE);
    }

    fn insert_invoice_account_entries(
        &self,
        invoice: &Invoice,
        entries: &Vec<AccountEntry>,
        table: TableDefinition<AccountEntryId, (NPubBytes, InvoiceId)>,
    ) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let mut invoice_account_entries_table = write_tx
                .open_table(table)
                .expect("failed to open invoice account table");
            let seller_npub = invoice.seller_npub().to_bytes();
            let invoice_id = invoice.id();
            for entry in entries {
                invoice_account_entries_table
                    .insert(entry.id(), (seller_npub, invoice_id))
                    .expect("failed to insert invoice account entry");
            }
        }
        write_tx
            .commit()
            .expect("failed to commit new invoice account entries transaction");
    }

    pub fn get_ar_invoice_for_account_entry(&self, entry_id: &AccountEntryId) -> Option<Invoice> {
        self.get_invoice_for_account_entry(
            entry_id,
            ACCOUNT_ENTRY_AR_INVOICE_TABLE,
            AR_INVOICE_ID_TABLE,
        )
    }

    pub fn get_ap_invoice_for_account_entry(&self, entry_id: &AccountEntryId) -> Option<Invoice> {
        self.get_invoice_for_account_entry(
            entry_id,
            ACCOUNT_ENTRY_AP_INVOICE_TABLE,
            AP_INVOICE_ID_TABLE,
        )
    }

    fn get_invoice_for_account_entry(
        &self,
        entry_id: &AccountEntryId,
        entry_table: TableDefinition<AccountEntryId, (NPubBytes, InvoiceId)>,
        invoice_table: TableDefinition<(NPubBytes, InvoiceId), Invoice>,
    ) -> Option<Invoice> {
        let read_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let invoice_account_entries_table = read_tx
            .open_table(entry_table)
            .expect("failed to open invoice account table");
        let invoice_id = invoice_account_entries_table
            .get(entry_id)
            .expect("failed to get invoice id by account entry id")
            .map(|id| id.value())
            .expect("account entry not found");
        let invoice_id_table = read_tx
            .open_table(invoice_table)
            .expect("failed to open invoice table");
        invoice_id_table
            .get(invoice_id)
            .expect("failed to get invoice by id")
            .map(|invoice| invoice.value())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::catalog::types::CatalogItem;
    use crate::cost_basis::types::ExchangeRateSource::CoindeskDayOpen;
    use crate::invoice::types::{DueDate, InvoiceItem, PaymentMethod};
    use bdk_wallet::bitcoin::Address;
    use chrono::Utc;
    use nostr_sdk::Keys;
    use rust_decimal::Decimal;
    use std::str::FromStr;
    use tempfile::NamedTempFile;

    #[test]
    fn test_insert_invoice() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(Arc::new(db));

        let seller_keys = Keys::generate();
        let buyer_keys = Keys::generate();
        let address = Address::from_str("tb1q2cafseyjlfmp4z6wj4klwuuxckwp7vddxyjeu4")
            .unwrap()
            .assume_checked();
        let payment_methods = [PaymentMethod::Bitcoin {
            percent: Decimal::new(100, 0),
            address: address.clone(),
            source: CoindeskDayOpen,
        }];
        let catalog_item = CatalogItem::new(
            seller_keys.public_key,
            "TEST-ITEM-01",
            "hours",
            Decimal::new(150000, 2),
            "Consulting",
        );
        let items = [InvoiceItem::new(Decimal::new(200, 2), &catalog_item)];

        let new_invoice = Invoice::new(
            seller_keys.public_key,
            buyer_keys.public_key,
            Utc::now(),
            DueDate::NetDays(10),
            payment_methods.into(),
            items.into(),
        );
        invoice_db.insert_ap_invoice(&new_invoice);
        let invoice_by_address = invoice_db.get_ap_invoice_by_address(&address);
        dbg!(invoice_by_address);
    }

    #[test]
    fn test_update_invoice() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(Arc::new(db));

        let seller_keys = Keys::generate();
        let buyer_keys = Keys::generate();
        let payment_methods = [PaymentMethod::Bitcoin {
            percent: Decimal::new(100, 0),
            address: Address::from_str("tb1q2cafseyjlfmp4z6wj4klwuuxckwp7vddxyjeu4")
                .unwrap()
                .assume_checked(),
            source: CoindeskDayOpen,
        }];
        let catalog_item = CatalogItem::new(
            seller_keys.public_key,
            "TEST-ITEM-01",
            "hours",
            Decimal::new(150000, 2),
            "Consulting",
        );
        let items = [InvoiceItem::new(Decimal::new(200, 2), &catalog_item)];

        let new_invoice = Invoice::new(
            seller_keys.public_key,
            buyer_keys.public_key,
            Utc::now(),
            DueDate::NetDays(10),
            payment_methods.into(),
            items.into(),
        );
        invoice_db.insert_ap_invoice(&new_invoice);
        dbg!(&new_invoice);
        dbg!(&new_invoice.total());

        let get_invoice = invoice_db.get_ap_invoice(seller_keys.public_key, new_invoice.id());
        dbg!(&get_invoice);

        let mut updated_invoice = new_invoice.clone();
        updated_invoice.set_memo("new updated memo.");
        invoice_db.insert_ap_invoice(&updated_invoice);
        let get_updated_invoice =
            invoice_db.get_ap_invoice(new_invoice.seller_npub(), new_invoice.id());
        dbg!(&get_updated_invoice);
        dbg!(&updated_invoice.due_date());
    }

    #[test]
    fn test_ap_get_by_invoice_number() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(Arc::new(db));
        let seller_npub = Keys::generate();
        let buyer_npub = Keys::generate();
        let payment_methods = [PaymentMethod::Bitcoin {
            percent: Decimal::new(100, 0),
            address: Address::from_str("tb1q2cafseyjlfmp4z6wj4klwuuxckwp7vddxyjeu4")
                .unwrap()
                .assume_checked(),
            source: CoindeskDayOpen,
        }];
        let catalog_item = CatalogItem::new(
            seller_npub.public_key,
            "TEST-ITEM-01",
            "hours",
            Decimal::new(150000, 2),
            "Consulting",
        );
        let items = [InvoiceItem::new(Decimal::new(200, 2), &catalog_item)];

        let new_invoice = Invoice::new(
            seller_npub.public_key,
            buyer_npub.public_key,
            Utc::now(),
            DueDate::NetDays(10),
            payment_methods.into(),
            items.into(),
        );
        invoice_db.insert_ap_invoice(&new_invoice);
        dbg!(&new_invoice);
        let get_invoice = invoice_db.get_ap_invoice(new_invoice.seller_npub(), new_invoice.id());
        dbg!(&get_invoice);
    }
}
