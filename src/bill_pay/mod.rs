// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::cost_basis::ExchangeRate;
use crate::invoice::Invoice;
use bdk_wallet::bitcoin::{Amount, Psbt};
use chrono::{DateTime, Utc};
use nostr_sdk::PublicKey;
use serde::{Deserialize, Serialize};

/// A bitcoin transaction that pays multiple vendor invoices due at the same time from a given
/// bitcoin wallet. Each invoice has a bitcoin address to send payment to as specified by its
/// payment method.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct BtcPaymentBatch {
    // batch number
    number: String,
    // status
    status: Status,
    // wallet name
    wallet: String,
    // payment date and time
    date: DateTime<Utc>,
    // nostr npubs of required signers
    required_signers: Vec<PublicKey>,
    // nostr npubs optional signers
    optional_signers: Vec<PublicKey>,
    // partially or fully signed transaction
    psbt: Psbt,
    // bitcoin transaction fee
    fee: Amount,
    // exchange rate to BTC
    exchange_rate: ExchangeRate,
    // invoices paid
    invoices: Vec<Invoice>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum Status {
    New,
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
