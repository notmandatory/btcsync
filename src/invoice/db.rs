// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::invoice::{Invoice, InvoiceId, InvoiceItem};
use redb::{Database, MultimapTableDefinition, ReadableTable, TableDefinition};

const AP_INVOICE_ID_TABLE: TableDefinition<InvoiceId, Invoice> =
    TableDefinition::new("ap_invoice_id_table");

const AP_INVOICE_BTC_ADDRESS_TABLE: TableDefinition<String, InvoiceId> =
    TableDefinition::new("ap_invoice_btc_address_table");

const AP_INVOICE_ITEM_TABLE: MultimapTableDefinition<InvoiceId, InvoiceItem> =
    MultimapTableDefinition::new("ap_invoice_item_table");

const AR_INVOICE_ID_TABLE: TableDefinition<InvoiceId, Invoice> =
    TableDefinition::new("ar_invoice_id_table");

const AR_INVOICE_BTC_ADDRESS_TABLE: TableDefinition<String, InvoiceId> =
    TableDefinition::new("ar_invoice_btc_address_table");

pub struct InvoiceDb<'db>(&'db Database);

impl<'db> InvoiceDb<'db> {
    pub fn new(db: &'db Database) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        write_tx
            .open_table(AP_INVOICE_ID_TABLE)
            .expect("failed to ap invoice id table for write");
        write_tx
            .open_table(AP_INVOICE_BTC_ADDRESS_TABLE)
            .expect("failed to ap invoice btc address table for write");
        write_tx
            .open_table(AR_INVOICE_ID_TABLE)
            .expect("failed to ar invoice id table for write");
        write_tx
            .open_table(AR_INVOICE_BTC_ADDRESS_TABLE)
            .expect("failed to ar invoice btc address table for write");

        InvoiceDb(db)
    }

    pub fn new_invoice(&self, mut invoice: Invoice) -> (InvoiceId, Invoice) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let (invoice_id, invoice) = {
            let mut ap_invoice_id_table = write_tx
                .open_table(AP_INVOICE_ID_TABLE)
                .expect("failed to ap invoice id table");
            // find next invoice id
            let opt_last_id: Option<InvoiceId> = ap_invoice_id_table
                .last()
                .expect("failed to get last invoice")
                .map(|(inv_id_ag, _)| inv_id_ag.value());
            let invoice_id = if let Some(last_id) = opt_last_id {
                last_id + 1
            } else {
                0
            };
            // set invoice id and insert invoice
            invoice.set_number(format!("INV-{}", invoice_id));
            let found = ap_invoice_id_table
                .insert(invoice_id, &invoice)
                .expect("failed to insert new invoice");
            assert!(!found.is_some(), "duplicate invoice id found");
            // insert any btc addresses associated with this invoice
            let addresses = invoice.addresses();
            if !addresses.is_empty() {
                let mut ap_invoice_btc_address_table = write_tx
                    .open_table(AP_INVOICE_BTC_ADDRESS_TABLE)
                    .expect("failed to ap invoice btc address table");
                addresses.iter().cloned().for_each(|address| {
                    ap_invoice_btc_address_table
                        // TODO check addresses match configured network
                        .insert(address.assume_checked().to_string(), invoice_id)
                        .expect("failed to insert invoice btc address");
                });
            }
            (invoice_id, invoice)
        };
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
        (invoice_id, invoice)
    }

    pub fn update_invoice(&self, invoice_id: InvoiceId, invoice: Invoice) -> (InvoiceId, Invoice) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let (invoice_id, invoice) = {
            let mut ap_invoice_id_table = write_tx
                .open_table(AP_INVOICE_ID_TABLE)
                .expect("failed to ap invoice id table");
            let found = ap_invoice_id_table
                .insert(invoice_id, &invoice)
                .expect("failed to insert new invoice");
            assert!(found.is_some(), "existing with invoice id not found");
            let mut ap_invoice_btc_address_table = write_tx
                .open_table(AP_INVOICE_BTC_ADDRESS_TABLE)
                .expect("failed to open ap invoice btc address table");
            // remove original found btc addresses
            if let Some(found) = found {
                let found_addresses = found.value().addresses();
                found_addresses.iter().cloned().for_each(|address| {
                    ap_invoice_btc_address_table
                        // TODO check addresses match configured network
                        .remove(address.assume_checked().to_string())
                        .expect("failed to remove invoice btc address");
                });
            }
            // re-insert btc addresses associated with updated invoice
            let addresses = &invoice.addresses();
            addresses.iter().cloned().for_each(|address| {
                ap_invoice_btc_address_table
                    // TODO check addresses match configured network
                    .insert(address.assume_checked().to_string(), invoice_id)
                    .expect("failed to insert invoice btc address");
            });
            (invoice_id, invoice)
        };
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
        (invoice_id, invoice)
    }

    pub fn get_invoice(&self, invoice_id: InvoiceId) -> Option<Invoice> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let ap_invoice_id_table = read_tx
            .open_table(AP_INVOICE_ID_TABLE)
            .expect("failed to ap invoice id table");
        ap_invoice_id_table.get(invoice_id).expect("failed to get invoice id")
            .map(|invoice| invoice.value())
    }
}

impl redb::Value for Invoice {
    type SelfType<'a> = Invoice;
    type AsBytes<'a> = Vec<u8>;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn from_bytes<'a>(value_bytes: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        ciborium::from_reader(value_bytes).expect("Failed to deserialize value")
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        let mut serialized = Vec::<u8>::new();
        ciborium::into_writer(value, &mut serialized).expect("Failed to serialize value");
        serialized
    }

    fn type_name() -> redb::TypeName {
        redb::TypeName::new(stringify!(Invoice))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invoice::DueDate;
    use chrono::{DateTime, Utc};
    use tempfile::NamedTempFile;

    #[test]
    fn test_insert_invoice() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(&db);
        let new_invoice = Invoice::new("INV1","seller1", "buyer1", Utc::now(), DueDate::NetDays(10));
        let (invoice_id, invoice) = invoice_db.new_invoice(new_invoice);
        dbg!(&invoice_id);
        dbg!(&invoice);
        let (invoice_id2, invoice2) = invoice_db.new_invoice(invoice);
        dbg!(&invoice_id2);
        dbg!(&invoice2);
    }

    #[test]
    fn test_update_invoice() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(&db);
        let new_invoice = Invoice::new("INV1","seller1", "buyer1", Utc::now(), DueDate::NetDays(10));
        let (invoice_id, invoice) = invoice_db.new_invoice(new_invoice);
        dbg!(&invoice_id);
        dbg!(&invoice);
        let get_invoice = invoice_db.get_invoice(invoice_id);
        dbg!(&get_invoice);

        let mut updated_invoice = invoice.clone();
        updated_invoice.set_memo("new updated memo.");
        let (invoice_id, updated_invoice) = invoice_db.update_invoice(invoice_id, updated_invoice);
        dbg!(&updated_invoice);
        let get_updated_invoice = invoice_db.get_invoice(invoice_id);
        dbg!(&get_updated_invoice);
        dbg!(&updated_invoice.due_date());
    }
}
