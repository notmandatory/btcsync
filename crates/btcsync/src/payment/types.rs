// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::invoice::InvoiceId;
use crate::ulid_id;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::{Amount, Psbt};
use bdk_wallet::bitcoin::Transaction;
use chrono::{DateTime, Utc};
use nostr_sdk::PublicKey;
use redb_derive::RedbSerdeValue;
use serde::{Deserialize, Serialize};

ulid_id!(BtcPaymentId);

/// A bitcoin transaction that pays multiple vendor invoices due at the same time from a given
/// bitcoin wallet. Each invoice has a bitcoin address to send payment to as specified by its
/// payment method.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
pub struct BtcPayment {
    /// BTC payment id.
    id: BtcPaymentId,
    /// status
    status: Status,
    /// wallet name
    wallet_name: String,
    /// payment date and time
    date: DateTime<Utc>,
    /// BTC partially or fully signed transaction, not finalized
    psbt: Option<Psbt>,
    /// BTC transaction created by finalized psbt and/or broadcast to btc network
    btc_tx: Option<Transaction>,
    /// seller and invoice ids for ap invoices being paid
    ap_invoice_ids: Vec<(PublicKey, InvoiceId)>,
}

impl BtcPayment {
    pub fn new(
        wallet_name: String,
        date: DateTime<Utc>,
        ap_invoice_ids: Vec<(PublicKey, InvoiceId)>,
    ) -> BtcPayment {
        BtcPayment {
            id: BtcPaymentId::new(),
            status: Status::New,
            wallet_name,
            date,
            psbt: None,
            btc_tx: None,
            ap_invoice_ids,
        }
    }

    pub fn set_psbt(&mut self, psbt: Psbt) {
        self.psbt = Some(psbt);
    }

    pub fn set_btc_tx(&mut self, btc_tx: Transaction) {
        self.btc_tx = Some(btc_tx);
    }

    pub fn id(&self) -> &BtcPaymentId {
        &self.id
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn wallet_name(&self) -> &str {
        &self.wallet_name
    }

    pub fn date(&self) -> &DateTime<Utc> {
        &self.date
    }

    pub fn psbt(&self) -> Option<Psbt> {
        self.psbt.clone()
    }

    pub fn btc_tx(&self) -> Option<Transaction> {
        self.btc_tx.clone()
    }

    pub fn ap_invoice_ids(&self) -> &Vec<(PublicKey, InvoiceId)> {
        &self.ap_invoice_ids
    }

    pub fn tx_fee(&self) -> Option<Amount> {
        self.psbt
            .iter()
            .map(|psbt| psbt.fee().expect("could not get fee from psbt"))
            .next()
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum Status {
    New,
    /// PSBT sent to signers
    Sent,
    /// PSBT partially signed
    Signing,
    /// PSBT fully signed and finalized
    Signed,
    /// bitcoin Tx broadcast
    Broadcast,
    /// bitcoin Tx confirming 1..6 blocks deep
    Pending,
    /// bitcoin Tx confirmed > 6 blocks deep
    Confirmed,
    /// Posted to gl accounts. Payment must be confirmed first.
    Posted,
    /// buyer voided before broadcast (or double spent input?)
    Void,
}
