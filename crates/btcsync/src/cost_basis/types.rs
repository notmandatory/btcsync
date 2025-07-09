// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::Amount;
use chrono::{DateTime, Utc};
use redb_derive::RedbSerdeValue;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};
use std::str::FromStr;

/// Fiat currency code and id i.e. ISO 4217, use > 2000 for non-ISO 4217 currencies like BTC
/// https://en.wikipedia.org/wiki/ISO_4217
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
pub enum CurrencyCode {
    Ars = 32,
    Aud = 36,
    Brl = 986,
    Cad = 124,
    Chf = 756,
    Eur = 978,
    Jpy = 392,
    Usd = 840,
}

impl CurrencyCode {
    /// Decimal points.
    pub fn scale(&self) -> u32 {
        match &self {
            CurrencyCode::Jpy => 0,
            _ => 2,
        }
    }
}

impl Display for CurrencyCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", format!("{:?}", self).to_uppercase())
    }
}

/// Fiat exchange rate amount per 1 BTC.
#[derive(Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct ExchangeRate {
    pub currency: CurrencyCode,
    pub rate: Decimal,
    /// Source of exchange rate
    pub source: ExchangeRateSource,
}

impl ExchangeRate {
    pub fn new(currency: CurrencyCode, rate: Decimal, source: ExchangeRateSource) -> Self {
        Self {
            currency,
            rate,
            source,
        }
    }
}

impl Debug for ExchangeRate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} / BTC, {:?}",
            self.rate.round_dp(self.currency.scale()),
            self.currency,
            self.source
        )
    }
}

/// Fiat cost basis method.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
pub enum CostBasisMethod {
    Fifo,
    Lifo,
    Average,
}

impl FromStr for CostBasisMethod {
    type Err = String;
    fn from_str(method: &str) -> Result<Self, Self::Err> {
        match method {
            "Fifo" => Ok(CostBasisMethod::Fifo),
            "Lifo" => Ok(CostBasisMethod::Lifo),
            "Average" => Ok(CostBasisMethod::Average),
            _ => Err(format!("Invalid cost basis method: {}", method)),
        }
    }
}

pub type BtcBuyId = u32;

/// Used to track the fiat cost for BTC bought.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
pub struct BtcBuy {
    // Date and time of buy
    pub date_time: DateTime<Utc>,
    /// Original Amount of BTC bought
    pub bought_btc: Amount,
    /// Fiat currency per BTC, eg. 50_000.00 USD
    pub exchange_rate: ExchangeRate,
    /// Remaining Amount of BTC not yet sold
    pub remaining_btc: Amount,
    /// Unique reference, e.g. Txid
    pub reference: String,
}

impl BtcBuy {
    pub fn new(
        date_time: DateTime<Utc>,
        bought_btc: Amount,
        exchange_rate: ExchangeRate,
        reference: String,
    ) -> BtcBuy {
        BtcBuy {
            date_time,
            bought_btc,
            exchange_rate,
            remaining_btc: bought_btc,
            reference,
        }
    }
}

/// Sale of BTC for fiat cost basis details.
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum CostBasis {
    Lots(Vec<(BtcBuyId, Amount, ExchangeRate)>),
    Average {
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        exchange_rate: ExchangeRate,
    },
}

pub type BtcSellId = u32;

/// Used to track the fiat cost basis for BTC sold.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
pub struct BtcSell {
    /// Date and time of sale
    pub date_time: DateTime<Utc>,
    /// Amount of BTC sold
    pub sold_btc: Amount,
    /// Fiat currency per BTC, eg. 50_000.00 USD
    pub exchange_rate: ExchangeRate,
    /// BtcBuy cost basis details
    pub cost_basis: CostBasis,
    /// Unique reference, e.g. Txid
    pub reference: String,
}

impl BtcSell {
    pub fn new(
        date_time: DateTime<Utc>,
        amount: Amount,
        exchange_rate: ExchangeRate,
        cost_basis: CostBasis,
        reference: String,
    ) -> BtcSell {
        BtcSell {
            date_time,
            sold_btc: amount,
            exchange_rate,
            cost_basis,
            reference,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq, Ord, PartialOrd, Clone)]
pub enum ExchangeRateSource {
    #[default]
    CoindeskDayOpen,
    CoindeskSpot,
    Custom(String),
}
