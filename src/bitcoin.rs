// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bdk_wallet::bitcoin::{Amount, Transaction};
use bdk_wallet::chain::{Anchor, ChainPosition, ConfirmationBlockTime};
use bdk_wallet::{Wallet, WalletTx};
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::prelude::ToPrimitive;
use std::fmt::Display;
use std::sync::Arc;

pub struct TxDetails {
    pub tx: Arc<Transaction>,
    pub tx_type: TxType,
    pub tx_status: TxStatus,
}

impl TxDetails {
    pub fn new(wallet: &Wallet, wallet_tx: &WalletTx) -> Self {
        let tx = wallet_tx.tx_node.tx.clone();
        let (sent, received) = wallet.sent_and_received(&tx);

        let tx_type = if sent > received {
            // sent payment
            let fee = wallet.calculate_fee(&tx).unwrap();
            let amount = sent - received - fee;
            TxType::Sent { amount, fee }
        } else {
            // received payment
            let amount = received - sent;
            TxType::Received(amount)
        };

        let wallet_tip = wallet.latest_checkpoint().height();
        let tx_status = match wallet_tx.chain_position {
            ChainPosition::Confirmed { anchor, .. } => {
                let date_time = Utc
                    .timestamp_opt(anchor.confirmation_time.to_i64().unwrap(), 0)
                    .unwrap();
                let confirmations = wallet_tip - anchor.confirmation_height_upper_bound() + 1;
                if confirmations < 6 {
                    TxStatus::Confirming {
                        date_time,
                        confirmations,
                    }
                } else {
                    let height = anchor.confirmation_height_upper_bound();
                    TxStatus::Confirmed { date_time, height }
                }
            }
            ChainPosition::Unconfirmed { .. } => TxStatus::Unconfirmed,
        };

        Self {
            tx,
            tx_type,
            tx_status,
        }
    }
}

pub enum TxType {
    Received(Amount),
    Sent { amount: Amount, fee: Amount },
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum TxStatus {
    Unconfirmed,
    Confirming {
        date_time: DateTime<Utc>,
        confirmations: u32,
    },
    Confirmed {
        date_time: DateTime<Utc>,
        height: u32,
    },
}

impl TxStatus {
    pub fn is_confirmed(&self) -> bool {
        matches!(self, TxStatus::Confirmed { .. })
    }

    pub fn date_time(&self) -> Option<DateTime<Utc>> {
        match &self {
            TxStatus::Unconfirmed => None,
            TxStatus::Confirming { date_time, .. } => Some(*date_time),
            TxStatus::Confirmed { date_time, .. } => Some(*date_time),
        }
    }
}

impl Display for TxStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            TxStatus::Unconfirmed => write!(f, "UNCONFIRMED"),
            TxStatus::Confirming {
                date_time,
                confirmations,
            } => write!(f, "CONFIRMING({}) @ {}", confirmations, date_time),
            TxStatus::Confirmed { date_time, .. } => write!(f, "CONFIRMED @ {}", date_time),
        }
    }
}
