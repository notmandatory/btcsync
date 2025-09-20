// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::cost_basis::types::CurrencyCode::Btc;
use crate::ulid_id;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::Amount;
use chrono::{DateTime, Utc};
use redb_derive::RedbSerdeValue;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};
use std::str::FromStr;

/// Fiat currency code if valid ISO 4217
/// https://en.wikipedia.org/wiki/ISO_4217
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
pub enum CurrencyCode {
    Ars,
    Aud,
    Brl,
    Cad,
    Chf,
    Eur,
    Jpy,
    Usd,
    Btc,
}

impl CurrencyCode {
    /// Digits after the decimal point.
    pub fn scale(&self) -> u32 {
        match &self {
            CurrencyCode::Jpy => 0,
            CurrencyCode::Btc => 8,
            _ => 2,
        }
    }

    /// Fiat currency id if valid ISO 4217
    /// https://en.wikipedia.org/wiki/ISO_4217
    pub fn iso_4217_id(&self) -> Option<u32> {
        match &self {
            CurrencyCode::Ars => Some(32),
            CurrencyCode::Aud => Some(36),
            CurrencyCode::Brl => Some(986),
            CurrencyCode::Cad => Some(124),
            CurrencyCode::Chf => Some(756),
            CurrencyCode::Eur => Some(978),
            CurrencyCode::Jpy => Some(392),
            CurrencyCode::Usd => Some(840),
            CurrencyCode::Btc => None,
        }
    }

    pub fn decimal_from_f64(&self, value: f64) -> Decimal {
        Decimal::from_f64(value).unwrap().round_dp(self.scale())
    }
}

impl Display for CurrencyCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", format!("{self:?}").to_uppercase())
    }
}

/// Fiat currency exchange rate, amount per 1 BTC.
#[derive(Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct BtcExchangeRate {
    pub currency: CurrencyCode,
    pub rate: Decimal,
}

impl BtcExchangeRate {
    pub fn new(currency: CurrencyCode, rate: Decimal) -> Self {
        Self { currency, rate }
    }

    pub fn to_btc(&self, fiat_amount: Decimal) -> Decimal {
        (fiat_amount / self.rate).round_dp(Btc.scale())
    }

    pub fn from_btc(&self, btc_amount: Decimal) -> Decimal {
        (self.rate * btc_amount).round_dp(self.currency.scale())
    }
}

impl Debug for BtcExchangeRate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} / BTC",
            self.rate.round_dp(self.currency.scale()),
            self.currency,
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
            _ => Err(format!("Invalid cost basis method: {method}")),
        }
    }
}

ulid_id!(BtcBuyId);

/// Used to track the fiat cost for BTC bought.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
pub struct BtcBuy {
    pub id: BtcBuyId,
    // Date and time of buy
    pub date_time: DateTime<Utc>,
    /// Original Amount of BTC bought
    pub bought_btc: Amount,
    /// Fiat currency per BTC, eg. 50_000.00 USD
    pub exchange_rate: BtcExchangeRate,
    /// Source of exchange rate
    pub source: ExchangeRateSource,
    /// Remaining Amount of BTC not yet sold
    pub remaining_btc: Amount,
    // TODO Txid should be used here instead of String
    /// Unique reference, e.g. Txid
    pub reference: String,
}

impl BtcBuy {
    pub fn new(
        date_time: DateTime<Utc>,
        bought_btc: Amount,
        exchange_rate: BtcExchangeRate,
        source: ExchangeRateSource,
        reference: String,
    ) -> BtcBuy {
        BtcBuy {
            id: BtcBuyId::new(),
            date_time,
            bought_btc,
            exchange_rate,
            source,
            remaining_btc: bought_btc,
            reference,
        }
    }
}

/// Sale of BTC for fiat cost basis details.
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum CostBasis {
    Lots(Vec<(BtcBuyId, Amount, BtcExchangeRate)>),
    Average {
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        exchange_rate: BtcExchangeRate,
    },
}

ulid_id!(BtcSellId);

/// Used to track the fiat cost basis for BTC sold.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
pub struct BtcSell {
    pub id: BtcSellId,
    /// Date and time of sale
    pub date_time: DateTime<Utc>,
    /// Amount of BTC sold
    pub sold_btc: Amount,
    /// Fiat currency per BTC, eg. 50_000.00 USD
    pub exchange_rate: BtcExchangeRate,
    /// Source of exchange rate
    pub source: ExchangeRateSource,
    /// BtcBuy cost basis details
    pub cost_basis: CostBasis,
    // TODO Txid should be used here instead of String
    /// Unique reference, e.g. Txid
    pub reference: String,
}

impl BtcSell {
    pub fn new(
        date_time: DateTime<Utc>,
        amount: Amount,
        exchange_rate: BtcExchangeRate,
        source: ExchangeRateSource,
        cost_basis: CostBasis,
        reference: String,
    ) -> BtcSell {
        BtcSell {
            id: BtcSellId::new(),
            date_time,
            sold_btc: amount,
            exchange_rate,
            source,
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
    Fixed(BtcExchangeRate),
    Custom(String),
}

#[cfg(test)]
mod test {
    use crate::cost_basis::types::BtcExchangeRate;
    use crate::cost_basis::types::CurrencyCode::{Btc, Usd};
    use rust_decimal::Decimal;
    use rust_decimal::prelude::FromPrimitive;

    #[test]
    fn test_btc_exchange_rate() {
        // exchange $100,000 USD for 0.87997184 BTC at 113,640.00 USD each
        let usd_amount = Decimal::from_f64(100_000.00).unwrap().round_dp(Usd.scale());
        let btc_amount = Decimal::from_f64(0.87997184).unwrap().round_dp(Btc.scale());
        let exchange_rate = BtcExchangeRate::new(Usd, Decimal::from_f32(113_640.00).unwrap());
        assert_eq!(btc_amount, exchange_rate.to_btc(usd_amount));
        assert_eq!(usd_amount, exchange_rate.from_btc(btc_amount));
    }
}
