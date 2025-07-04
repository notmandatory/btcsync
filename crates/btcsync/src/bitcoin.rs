// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bdk_wallet::chain::{Anchor, ChainPosition, ConfirmationBlockTime};
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::prelude::ToPrimitive;
use std::fmt::Display;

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

impl From<(u32, &ChainPosition<ConfirmationBlockTime>)> for TxStatus {
    fn from((chain_tip, chain_position): (u32, &ChainPosition<ConfirmationBlockTime>)) -> Self {
        match chain_position {
            ChainPosition::Confirmed { anchor, .. } => {
                let date_time = Utc
                    .timestamp_opt(anchor.confirmation_time.to_i64().unwrap(), 0)
                    .unwrap();
                let confirmations = chain_tip - anchor.confirmation_height_upper_bound() + 1;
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
        }
    }
}

impl TxStatus {
    pub fn is_confirming(&self) -> bool {
        matches!(self, TxStatus::Confirming { .. })
    }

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
