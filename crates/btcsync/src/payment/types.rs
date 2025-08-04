// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::config::BankConfig;
use crate::invoice::InvoiceId;
use crate::ulid_id;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::Psbt;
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
    status: BtcPaymentStatus,
    /// wallet name
    wallet_name: String,
    /// payment date and time
    date: DateTime<Utc>,
    /// BTC partially or fully signed transaction, not finalized
    psbt: Option<Psbt>,
    /// BTC transaction created by finalized psbt and/or broadcast to btc network
    btc_tx: Option<Transaction>,
    /// seller and invoice ids for invoices being paid
    invoice_ids: Vec<(PublicKey, InvoiceId)>,
}

impl BtcPayment {
    pub fn new(
        wallet_name: String,
        date: DateTime<Utc>,
        ap_invoice_ids: Vec<(PublicKey, InvoiceId)>,
    ) -> BtcPayment {
        BtcPayment {
            id: BtcPaymentId::new(),
            status: BtcPaymentStatus::New,
            wallet_name,
            date,
            psbt: None,
            btc_tx: None,
            invoice_ids: ap_invoice_ids,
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

    pub fn status(&self) -> &BtcPaymentStatus {
        &self.status
    }

    pub fn set_status(&mut self, status: BtcPaymentStatus) {
        self.status = status;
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

    pub fn invoice_ids(&self) -> &Vec<(PublicKey, InvoiceId)> {
        &self.invoice_ids
    }

    pub fn add_invoice_id(&mut self, seller_npub: PublicKey, id: InvoiceId) {
        if !self.invoice_ids.contains(&(seller_npub, id)) {
            self.invoice_ids.push((seller_npub, id));
        }
    }

    pub fn get_tx(&self) -> Option<Transaction> {
        if let Some(psbt) = &self.psbt {
            match psbt.clone().extract_tx() {
                Ok(tx) => Some(tx),
                Err(_) => None,
            }
        } else if let Some(tx) = &self.btc_tx {
            Some(tx.clone())
        } else {
            None
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum BtcPaymentStatus {
    New,
    /// PSBT sent to signers
    Sent,
    /// PSBT partially signed
    Signing,
    /// PSBT fully signed and finalized
    Signed,
    /// bitcoin Tx broadcast but unconfirmed
    Unconfirmed,
    /// bitcoin Tx confirming 1..6 blocks deep
    Confirming,
    /// bitcoin Tx confirmed > 6 blocks deep
    Confirmed,
    /// Posted to gl accounts. Payment must be confirmed first.
    Posted,
    /// buyer voided before broadcast (or double spent input?)
    Void,
}

ulid_id!(FiatPaymentId);

/// A fiat transaction that pays multiple vendor invoices due at the same time from a given
/// bank account.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
pub struct FiatPayment {
    /// Fiat payment id.
    id: FiatPaymentId,
    /// status
    status: FiatPaymentStatus,
    /// bank name
    bank_config: BankConfig,
    /// payment date and time
    date: DateTime<Utc>,
    /// seller and invoice ids for invoices being paid
    invoice_ids: Vec<(PublicKey, InvoiceId)>,
}

impl FiatPayment {
    pub fn new(
        bank_config: BankConfig,
        date: DateTime<Utc>,
        ap_invoice_ids: Vec<(PublicKey, InvoiceId)>,
    ) -> FiatPayment {
        FiatPayment {
            id: FiatPaymentId::new(),
            status: FiatPaymentStatus::New,
            bank_config,
            date,
            invoice_ids: ap_invoice_ids,
        }
    }

    pub fn id(&self) -> &FiatPaymentId {
        &self.id
    }

    pub fn status(&self) -> &FiatPaymentStatus {
        &self.status
    }

    pub fn set_status(&mut self, status: FiatPaymentStatus) {
        self.status = status;
    }

    pub fn bank_config(&self) -> &BankConfig {
        &self.bank_config
    }

    pub fn date(&self) -> &DateTime<Utc> {
        &self.date
    }

    pub fn invoice_ids(&self) -> &Vec<(PublicKey, InvoiceId)> {
        &self.invoice_ids
    }

    pub fn add_invoice_id(&mut self, seller_npub: PublicKey, id: InvoiceId) {
        if !self.invoice_ids.contains(&(seller_npub, id)) {
            self.invoice_ids.push((seller_npub, id));
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum FiatPaymentStatus {
    New,
    /// Posted to gl accounts. Payment must be confirmed first.
    Posted,
    /// Voided before it was confirmed and posted
    Void,
}
