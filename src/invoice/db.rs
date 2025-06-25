// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::contact::db::NPubBytes;
use crate::invoice::Invoice;
use bdk_wallet::bitcoin::Address;
use chrono::{DateTime, Datelike, Utc};
use nostr_sdk::{Event, EventId, PublicKey};
use redb::{Database, ReadableTable, TableDefinition};

// seller, number -> invoice
const AP_INVOICE_ID_TABLE: TableDefinition<(NPubBytes, String), Invoice> =
    TableDefinition::new("ap_invoice_id_table");

// address -> seller, number
const AP_INVOICE_BTC_ADDRESS_TABLE: TableDefinition<String, (NPubBytes, String)> =
    TableDefinition::new("ap_invoice_btc_address_table");

const AR_INVOICE_NUM_PREFIX: &str = "INV-";

// year, month -> number
const AR_INVOICE_NUM_TABLE: TableDefinition<(u32, u32), u32> =
    TableDefinition::new("ar_invoice_num_table");

// seller, number -> invoice
const AR_INVOICE_ID_TABLE: TableDefinition<(NPubBytes, String), Invoice> =
    TableDefinition::new("ar_invoice_id_table");

// address -> seller, number
const AR_INVOICE_BTC_ADDRESS_TABLE: TableDefinition<String, (NPubBytes, String)> =
    TableDefinition::new("ar_invoice_btc_address_table");

pub(super) struct InvoiceDb<'db>(&'db Database);

impl<'db> InvoiceDb<'db> {
    pub fn new(db: &'db Database) -> Self {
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
                .open_table(AR_INVOICE_NUM_TABLE)
                .expect("failed to open ar invoice next number table for write");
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
        invoice_id_table: TableDefinition<(NPubBytes, String), Invoice>,
        invoice_btc_address_table: TableDefinition<String, (NPubBytes, String)>,
    ) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let invoice_id = (invoice.seller.to_bytes(), invoice.number.clone());
            let mut invoice_id_table = write_tx
                .open_table(invoice_id_table)
                .expect("failed to open invoice id table");
            let found = invoice_id_table
                .insert(&invoice_id, invoice)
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
                    .insert(&address.to_string(), &invoice_id)
                    .expect("failed to insert invoice btc address");
            });
            invoice_id
        };
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
    }

    fn get_invoice(
        &self,
        invoice_id: (NPubBytes, String),
        invoice_id_table: TableDefinition<(NPubBytes, String), Invoice>,
    ) -> Option<Invoice> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let invoice_id_table = read_tx
            .open_table(invoice_id_table)
            .expect("failed to open invoice id table");
        invoice_id_table
            .get(invoice_id)
            .expect("failed to get invoice id")
            .map(|invoice| invoice.value())
    }

    fn get_invoice_by_address(
        &self,
        address: Address,
        invoice_id_table: TableDefinition<(NPubBytes, String), Invoice>,
        invoice_btc_address_table: TableDefinition<String, (NPubBytes, String)>,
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
        invoice_id
            .map(|id| {
                invoice_id_table
                    .get(id)
                    .expect("failed to get invoice id")
                    .map(|invoice| invoice.value())
            })
            .flatten()
    }

    pub fn insert_ap_invoice(&self, invoice: &Invoice) {
        self.insert_invoice(invoice, AP_INVOICE_ID_TABLE, AP_INVOICE_BTC_ADDRESS_TABLE);
    }

    fn get_invoices(
        &self,
        invoice_id_table: TableDefinition<(NPubBytes, String), Invoice>,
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
            .map(|((_seller, _number), invoice)| invoice)
            .collect::<Vec<_>>()
    }

    pub fn get_ap_invoices(&self) -> Vec<Invoice> {
        self.get_invoices(AP_INVOICE_ID_TABLE)
    }

    pub fn get_ar_invoices(&self) -> Vec<Invoice> {
        self.get_invoices(AR_INVOICE_ID_TABLE)
    }

    pub fn get_ap_invoice<S: Into<String>>(
        &self,
        seller: &PublicKey,
        number: S,
    ) -> Option<Invoice> {
        self.get_invoice((seller.to_bytes(), number.into()), AP_INVOICE_ID_TABLE)
    }

    pub fn get_ap_invoice_by_address(&self, address: Address) -> Option<Invoice> {
        self.get_invoice_by_address(address, AP_INVOICE_ID_TABLE, AP_INVOICE_BTC_ADDRESS_TABLE)
    }

    pub fn next_ar_invoice_number(&self, date: DateTime<Utc>) -> String {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let next = {
            let mut ar_invoice_num_table = write_tx
                .open_table(AR_INVOICE_NUM_TABLE)
                .expect("failed to open ar invoice number table for write");

            let year = date.year() as u32;
            let month = date.month();
            let current_num = ar_invoice_num_table
                .get(&(year, month))
                .expect("failed to get ar invoice number");
            let next_num = current_num
                .map(|ar_next_num| ar_next_num.value() + 1)
                .unwrap_or(1);
            ar_invoice_num_table
                .insert(&(year, month), next_num)
                .expect("failed to insert next ar invoice number");
            format!(
                "{}{}-{:02}-{:05}",
                AR_INVOICE_NUM_PREFIX, year, month, next_num
            )
        };
        write_tx
            .commit()
            .expect("failed to commit new ar invoice number");
        next
    }

    pub fn insert_ar_invoice(&self, invoice: &Invoice) {
        self.insert_invoice(invoice, AR_INVOICE_ID_TABLE, AR_INVOICE_BTC_ADDRESS_TABLE);
    }

    pub fn get_ar_invoice<S: Into<String>>(&self, seller: PublicKey, number: S) -> Option<Invoice> {
        self.get_invoice((seller.to_bytes(), number.into()), AR_INVOICE_ID_TABLE)
    }

    pub fn get_ar_invoice_by_address(&self, address: Address) -> Option<Invoice> {
        self.get_invoice_by_address(address, AR_INVOICE_ID_TABLE, AR_INVOICE_BTC_ADDRESS_TABLE)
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
mod test {
    use super::*;
    use crate::cost_basis::ExchangeRateSource::CoindeskDayOpen;
    use crate::invoice::{DueDate, InvoiceItem, PaymentMethod};
    use bdk_wallet::bitcoin::Address;
    use chrono::{TimeDelta, Utc};
    use nostr_sdk::Keys;
    use rust_decimal::Decimal;
    use std::ops::Add;
    use std::str::FromStr;
    use tempfile::NamedTempFile;

    #[test]
    fn test_insert_invoice() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(&db);
        let address = Address::from_str("tb1q2cafseyjlfmp4z6wj4klwuuxckwp7vddxyjeu4")
            .unwrap()
            .assume_checked();
        let payment_methods = [PaymentMethod::Bitcoin {
            percent: Decimal::new(100, 0),
            address: address.clone(),
            source: CoindeskDayOpen,
        }];
        let items = [InvoiceItem::new(
            Decimal::new(200, 2),
            "hours",
            Decimal::new(150000, 2),
            "Consulting",
        )];
        let seller_keys = Keys::generate();
        let buyer_keys = Keys::generate();
        let new_invoice = Invoice::new(
            "INV-2025-06-00001",
            seller_keys.public_key,
            buyer_keys.public_key,
            Utc::now(),
            DueDate::NetDays(10),
            payment_methods.into(),
            items.into(),
        );
        invoice_db.insert_ap_invoice(&new_invoice);
        let invoice_by_address = invoice_db.get_ap_invoice_by_address(address);
        dbg!(invoice_by_address);
    }

    #[test]
    fn test_update_invoice() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(&db);
        let payment_methods = [PaymentMethod::Bitcoin {
            percent: Decimal::new(100, 0),
            address: Address::from_str("tb1q2cafseyjlfmp4z6wj4klwuuxckwp7vddxyjeu4")
                .unwrap()
                .assume_checked(),
            source: CoindeskDayOpen,
        }];
        let items = [InvoiceItem::new(
            Decimal::new(200, 2),
            "hours",
            Decimal::new(150000, 2),
            "Consulting",
        )];
        let seller_keys = Keys::generate();
        let buyer_keys = Keys::generate();
        let new_invoice = Invoice::new(
            "INV-2025-06-00001",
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
        let seller_keys = Keys::generate();

        let get_invoice = invoice_db.get_ap_invoice(&seller_keys.public_key, "INV-2025-06-00001");
        dbg!(&get_invoice);

        let mut updated_invoice = new_invoice.clone();
        updated_invoice.set_memo("new updated memo.");
        invoice_db.insert_ap_invoice(&updated_invoice);
        let get_updated_invoice =
            invoice_db.get_ap_invoice(&seller_keys.public_key, "INV-2025-06-00001");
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
        let invoice_db = InvoiceDb::new(&db);
        let payment_methods = [PaymentMethod::Bitcoin {
            percent: Decimal::new(100, 0),
            address: Address::from_str("tb1q2cafseyjlfmp4z6wj4klwuuxckwp7vddxyjeu4")
                .unwrap()
                .assume_checked(),
            source: CoindeskDayOpen,
        }];
        let items = [InvoiceItem::new(
            Decimal::new(200, 2),
            "hours",
            Decimal::new(150000, 2),
            "Consulting",
        )];
        let seller_keys = Keys::generate();
        let buyer_keys = Keys::generate();
        let new_invoice = Invoice::new(
            "INV-2025-06-00001",
            seller_keys.public_key,
            buyer_keys.public_key,
            Utc::now(),
            DueDate::NetDays(10),
            payment_methods.into(),
            items.into(),
        );
        invoice_db.insert_ap_invoice(&new_invoice);
        dbg!(&new_invoice);
        let get_invoice = invoice_db.get_ap_invoice(&seller_keys.public_key, "INV-2025-06-00001");
        dbg!(&get_invoice);
    }

    #[test]
    fn test_ar_invoice_num() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Database::create(temp_db_file).expect("failed to create database");
        let invoice_db = InvoiceDb::new(&db);
        let ar_1 = invoice_db.next_ar_invoice_number(Utc::now());
        dbg!(&ar_1);
        let ar_2 = invoice_db.next_ar_invoice_number(Utc::now());
        dbg!(&ar_2);
        let ar_1 = invoice_db.next_ar_invoice_number(Utc::now().add(TimeDelta::weeks(5)));
        dbg!(&ar_1);
        let ar_2 = invoice_db.next_ar_invoice_number(Utc::now().add(TimeDelta::weeks(52)));
        dbg!(&ar_2);
    }
}
