// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::Address;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::address::NetworkUnchecked;
use bdk_wallet::chain::{Anchor, ChainPosition, ConfirmationBlockTime};
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Deserializer};
use std::fmt::Display;

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum TxStatus {
    Unconfirmed {
        date_time: DateTime<Utc>,
    },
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
            ChainPosition::Unconfirmed { first_seen, .. } => {
                let date_time = Utc
                    .timestamp_opt(
                        first_seen
                            .expect("missing first seen time")
                            .to_i64()
                            .unwrap(),
                        0,
                    )
                    .unwrap();
                TxStatus::Unconfirmed { date_time }
            }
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

    pub fn date_time(&self) -> DateTime<Utc> {
        match &self {
            TxStatus::Unconfirmed { date_time } => *date_time,
            TxStatus::Confirming { date_time, .. } => *date_time,
            TxStatus::Confirmed { date_time, .. } => *date_time,
        }
    }
}

impl Display for TxStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            TxStatus::Unconfirmed { date_time } => write!(f, "UNCONFIRMED @ {date_time}"),
            TxStatus::Confirming {
                date_time,
                confirmations,
            } => write!(f, "CONFIRMING({confirmations}) @ {date_time}"),
            TxStatus::Confirmed { date_time, height } => {
                write!(f, "CONFIRMED @ {date_time} ({height})")
            }
        }
    }
}

// TODO shouldn't need this or should be actually checked
pub fn assume_checked<'de, D>(deserializer: D) -> Result<Address, D::Error>
where
    D: Deserializer<'de>,
{
    let address_unchecked: Address<NetworkUnchecked> =
        Address::<NetworkUnchecked>::deserialize(deserializer)?;
    let address_checked = address_unchecked.assume_checked();
    Ok(address_checked)
}
