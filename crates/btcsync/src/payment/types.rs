// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::invoice::InvoiceId;
use crate::ulid_id;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::{Amount, Psbt};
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
    // BTC payment id
    id: BtcPaymentId,
    // status
    status: Status,
    // wallet name
    wallet_name: String,
    // payment date and time
    date: DateTime<Utc>,
    // partially or fully signed transaction
    psbt: Psbt,
    // seller and invoice ids for ap invoices being paid
    ap_invoice_ids: Vec<(PublicKey, InvoiceId)>,
}

impl BtcPayment {
    pub fn new(
        wallet_name: String,
        date: DateTime<Utc>,
        psbt: Psbt,
        ap_invoice_ids: Vec<(PublicKey, InvoiceId)>,
    ) -> BtcPayment {
        BtcPayment {
            id: BtcPaymentId::new(),
            status: Status::New,
            wallet_name,
            date,
            psbt,
            ap_invoice_ids,
        }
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

    pub fn psbt(&self) -> &Psbt {
        &self.psbt
    }

    pub fn ap_invoice_ids(&self) -> &Vec<(PublicKey, InvoiceId)> {
        &self.ap_invoice_ids
    }

    pub fn tx_fee(&self) -> Amount {
        self.psbt
            .fee()
            .expect("could not get fee from psbt")
            .clone()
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
    /// buyer voided before broadcast (or double spent input?)
    Void,
}
