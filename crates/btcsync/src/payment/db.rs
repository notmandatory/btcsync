// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::invoice::types::InvoiceId;
use crate::payment::types::{BtcPayment, BtcPaymentId};
use bdk_wallet::bitcoin::Txid;
use redb::{Database, ReadableTable, TableDefinition};

// number -> btc payment
const BTC_PAYMENT_ID_TABLE: TableDefinition<BtcPaymentId, BtcPayment> =
    TableDefinition::new("btc_payment_id_table");

// ap invoice btc txid -> btc payment number
const BTC_PAYMENT_TX_TABLE: TableDefinition<String, BtcPaymentId> =
    TableDefinition::new("btc_payment_tx_table");

// ap invoice id -> btc payment number
const BTC_PAYMENT_INVOICE_TABLE: TableDefinition<InvoiceId, BtcPaymentId> =
    TableDefinition::new("btc_payment_invoice_table");

pub(super) struct BtcPaymentDb<'db>(&'db Database);

impl<'db> BtcPaymentDb<'db> {
    pub fn new(db: &'db Database) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(BTC_PAYMENT_ID_TABLE)
                .expect("failed to open btc payment id table for write");
            write_tx
                .open_table(BTC_PAYMENT_TX_TABLE)
                .expect("failed to open btc payment ap invoice table for write");
            write_tx
                .open_table(BTC_PAYMENT_INVOICE_TABLE)
                .expect("failed to open btc payment invoice table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        BtcPaymentDb(db)
    }

    // insert new or update existing btc payment batch, also insert or update related ap invoices
    pub fn insert_btc_payment(&self, btc_payment: &BtcPayment) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let btc_payment_id = btc_payment.id();
            let mut payment_id_table = write_tx
                .open_table(BTC_PAYMENT_ID_TABLE)
                .expect("failed to open invoice id table");
            let found = payment_id_table
                .insert(btc_payment_id, btc_payment)
                .expect("failed to insert new btc payment")
                .map(|p| p.value());
            let mut payment_tx_table = write_tx
                .open_table(BTC_PAYMENT_TX_TABLE)
                .expect("failed to open payment tx table");
            let mut payment_invoice_table = write_tx
                .open_table(BTC_PAYMENT_INVOICE_TABLE)
                .expect("failed to open payment tx table");
            // remove original found tx ids and ap invoices
            if let Some(found) = &found {
                let found_txid = found.psbt().unsigned_tx.compute_txid();
                payment_tx_table
                    .remove(&found_txid.to_string())
                    .expect("failed to remove txid");
                let found_invoice_ids = found.ap_invoice_ids();
                found_invoice_ids.iter().for_each(|invoice_id| {
                    payment_invoice_table
                        .remove(invoice_id)
                        .expect("failed to remove invoice id");
                })
            }
            // re-insert associated btc tx id for payment psbt
            payment_tx_table
                .insert(
                    &btc_payment.psbt().unsigned_tx.compute_txid().to_string(),
                    btc_payment_id,
                )
                .expect("failed to insert btc payment txid");
            btc_payment.ap_invoice_ids().iter().for_each(|invoice_id| {
                payment_invoice_table
                    .insert(invoice_id, btc_payment_id)
                    .expect("failed to insert invoice id");
            });
            btc_payment_id
        };
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
    }

    pub fn get_btc_payment(&self, btc_payment_id: &BtcPaymentId) -> Option<BtcPayment> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let btc_payment_id_table = read_tx
            .open_table(BTC_PAYMENT_ID_TABLE)
            .expect("failed to open invoice id table");
        btc_payment_id_table
            .get(btc_payment_id)
            .expect("failed to get btc payment id")
            .map(|payment| payment.value())
    }

    pub fn get_btc_payment_by_txid(&self, txid: &Txid) -> Option<BtcPayment> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let btc_payment_id_table = read_tx
            .open_table(BTC_PAYMENT_ID_TABLE)
            .expect("failed to open btc payment id table");
        let btc_payment_tx_table = read_tx
            .open_table(BTC_PAYMENT_TX_TABLE)
            .expect("failed to open btc_payment ap invoice table");
        let btc_payment_id = btc_payment_tx_table
            .get(&txid.to_string())
            .expect("failed to get btc payment number by txid")
            .map(|id| id.value());
        btc_payment_id.and_then(|id| {
            btc_payment_id_table
                .get(id)
                .expect("failed to get btc payment")
                .map(|payment| payment.value())
        })
    }

    pub fn get_btc_payment_by_invoice(&self, invoice_id: &InvoiceId) -> Option<BtcPayment> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let btc_payment_id_table = read_tx
            .open_table(BTC_PAYMENT_ID_TABLE)
            .expect("failed to open btc payment id table");
        let btc_payment_invoice_table = read_tx
            .open_table(BTC_PAYMENT_INVOICE_TABLE)
            .expect("failed to open btc_payment ap invoice table");
        let btc_payment_id = btc_payment_invoice_table
            .get(invoice_id)
            .expect("failed to get btc payment number by invoice id")
            .map(|id| id.value());
        btc_payment_id.and_then(|id| {
            btc_payment_id_table
                .get(id)
                .expect("failed to get btc payment")
                .map(|payment| payment.value())
        })
    }

    pub fn get_payments(&self) -> Vec<BtcPayment> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let btc_payment_id_table = read_tx
            .open_table(BTC_PAYMENT_ID_TABLE)
            .expect("failed to open invoice id table");
        btc_payment_id_table
            .iter()
            .expect("failed to get btc payment iter")
            .map(|res| res.expect("failed to get btc payment"))
            .map(|(key_ag, payment_ag)| (key_ag.value(), payment_ag.value()))
            .map(|(_id, payment)| payment)
            .collect::<Vec<_>>()
    }
}

impl redb::Value for BtcPayment {
    type SelfType<'a> = BtcPayment;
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
        redb::TypeName::new(stringify!(BtcPaymentBatch))
    }
}
