// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::AccountEntryId;
use crate::contact::db::NPubBytes;
use crate::invoice::types::InvoiceId;
use crate::payment::types::{BtcPayment, BtcPaymentId};
use bdk_wallet::bitcoin::Txid;
use nostr_sdk::PublicKey;
use redb::{Database, ReadableTable, TableDefinition};
use std::sync::Arc;

// number -> btc payment
const BTC_PAYMENT_ID_TABLE: TableDefinition<BtcPaymentId, BtcPayment> =
    TableDefinition::new("btc_payment_id_table");

// TODO Txid should be used here instead of String
// ap invoice btc txid -> btc payment number
const BTC_PAYMENT_TX_TABLE: TableDefinition<String, BtcPaymentId> =
    TableDefinition::new("btc_payment_tx_table");

// ap invoice id -> btc payment number
const BTC_PAYMENT_INVOICE_TABLE: TableDefinition<(NPubBytes, InvoiceId), BtcPaymentId> =
    TableDefinition::new("btc_payment_invoice_table");

// account entry id -> payment id
const ACCOUNT_ENTRY_BTC_PAYMENT_TABLE: TableDefinition<AccountEntryId, BtcPaymentId> =
    TableDefinition::new("account_entry_btc_payment_table");

pub(super) struct BtcPaymentDb(Arc<Database>);

impl BtcPaymentDb {
    pub fn new(db: Arc<Database>) -> Self {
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
                let found_psbt_txid = found.psbt().map(|psbt| psbt.unsigned_tx.compute_txid());
                let found_tx_txid = found.btc_tx().map(|tx| tx.compute_txid());
                let found_txid = match (found_psbt_txid, found_tx_txid) {
                    (Some(psbt_txid), Some(txid)) => {
                        assert_eq!(psbt_txid, txid);
                        Some(txid)
                    }
                    (None, Some(txid)) => Some(txid),
                    (Some(psbt_txid), None) => Some(psbt_txid),
                    (None, None) => None,
                }
                .expect("No Txid found");
                payment_tx_table
                    .remove(&found_txid.to_string())
                    .expect("failed to remove txid");
                let found_invoice_ids = found.invoice_ids();
                found_invoice_ids
                    .iter()
                    .for_each(|(seller_id, invoice_id)| {
                        payment_invoice_table
                            .remove((seller_id.to_bytes(), *invoice_id))
                            .expect("failed to remove invoice id");
                    })
            }
            // re-insert associated btc tx id for payment psbt
            let new_psbt_txid = btc_payment
                .psbt()
                .map(|psbt| psbt.unsigned_tx.compute_txid());
            let new_tx_txid = btc_payment.btc_tx().map(|tx| tx.compute_txid());
            let new_txid = match (new_psbt_txid, new_tx_txid) {
                (Some(psbt_txid), Some(txid)) => {
                    assert_eq!(psbt_txid, txid);
                    Some(txid)
                }
                (None, Some(txid)) => Some(txid),
                (Some(psbt_txid), None) => Some(psbt_txid),
                (None, None) => None,
            }
            .expect("No new Txid found");
            payment_tx_table
                .insert(new_txid.to_string(), btc_payment_id)
                .expect("failed to insert btc payment txid");
            btc_payment
                .invoice_ids()
                .iter()
                .for_each(|&(npub, invoice_id)| {
                    payment_invoice_table
                        .insert(&(npub.to_bytes(), invoice_id), btc_payment_id)
                        .expect("failed to insert invoice id");
                });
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
            .expect("failed to open btc_payment txid table");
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

    pub fn get_btc_payment_by_invoice(
        &self,
        seller_npub: PublicKey,
        invoice_id: InvoiceId,
    ) -> Option<BtcPayment> {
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
            .get((seller_npub.to_bytes(), invoice_id))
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
