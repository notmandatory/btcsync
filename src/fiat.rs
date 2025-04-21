// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::fiat::CostBasisMethod::{AVERAGE, FIFO, LIFO};
use CurrencyCode::*;
use bdk_wallet::bitcoin::Amount;
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt::{Debug, Display};
use std::str::FromStr;

/// Fiat currency code and id i.e. ISO 4217, use > 2000 for non-ISO 4217 currencies like BTC
/// https://en.wikipedia.org/wiki/ISO_4217
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
pub enum CurrencyCode {
    ARS = 032,
    AUD = 036,
    BRL = 986,
    CAD = 124,
    CHF = 756,
    EUR = 978,
    JPY = 392,
    USD = 840,
}

impl CurrencyCode {
    /// Decimal points.
    pub fn scale(&self) -> u32 {
        match &self {
            JPY => 0,
            _ => 2,
        }
    }
}

#[derive(Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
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
            "{} {:?} / BTC, {:?}",
            self.rate.round_dp(self.currency.scale()),
            self.currency,
            self.source
        )
    }
}

/// Fiat cost basis method.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone, Copy)]
pub enum CostBasisMethod {
    FIFO,
    LIFO,
    AVERAGE,
}

impl FromStr for CostBasisMethod {
    type Err = String;
    fn from_str(method: &str) -> Result<Self, Self::Err> {
        match method {
            "FIFO" => Ok(FIFO),
            "LIFO" => Ok(LIFO),
            "AVERAGE" => Ok(AVERAGE),
            _ => Err(format!("Invalid cost basis method: {}", method).into()),
        }
    }
}

pub type BtcBuyId = u32;

/// Used to track the fiat cost for BTC bought.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
pub struct BtcBuy {
    pub id: BtcBuyId,
    // Date and time of buy
    pub datetime: DateTime<Utc>,
    /// Original Amount of BTC bought
    pub bought_btc: Amount,
    /// Fiat currency per BTC, eg. 50_000.00 USD
    pub exchange_rate: ExchangeRate,
    /// Remaining Amount of BTC not yet sold
    pub remaining_btc: Amount,
}

impl BtcBuy {
    pub fn new(
        id: BtcBuyId,
        datetime: DateTime<Utc>,
        bought_btc: Amount,
        exchange_rate: ExchangeRate,
    ) -> BtcBuy {
        BtcBuy {
            id,
            datetime,
            bought_btc,
            exchange_rate,
            remaining_btc: bought_btc,
        }
    }
}

/// Sale of BTC for fiat cost basis details.
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum CostBasis {
    Lots(Vec<(BtcBuyId, Amount)>),
    Average {
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        exchange_rate: ExchangeRate,
    },
}

pub type BtcSellId = u32;

/// Used to track the fiat cost basis for BTC sold.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct BtcSell {
    pub id: BtcSellId,
    /// Date and time of sale
    pub datetime: DateTime<Utc>,
    /// Amount of BTC sold
    pub sold_btc: Amount,
    /// Fiat currency per BTC, eg. 50_000.00 USD
    pub exchange_rate: ExchangeRate,
    /// BtcBuy cost basis details
    pub cost_basis: CostBasis,
}

impl BtcSell {
    pub fn new(
        id: BtcSellId,
        datetime: DateTime<Utc>,
        sold_btc: Amount,
        exchange_rate: ExchangeRate,
        cost_basis: CostBasis,
    ) -> BtcSell {
        BtcSell {
            id,
            datetime,
            sold_btc,
            exchange_rate,
            cost_basis,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq, Ord, PartialOrd, Copy, Clone)]
pub enum ExchangeRateSource {
    #[default]
    CoindeskPreviousDayClose,
    BtcBuysAverage,
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::config::Config;
    use rust_decimal::prelude::FromPrimitive;
    use std::collections::BTreeMap;

    fn test_btc_buy_tables() -> (
        BTreeMap<BtcBuyId, BtcBuy>,
        BTreeMap<DateTime<Utc>, BtcBuyId>,
    ) {
        let buy_0 = BtcBuy::new(
            0,
            DateTime::parse_from_rfc3339("2025-04-18T16:00:00-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.0).unwrap(),
            ExchangeRate::new(USD, Decimal::from(50_000), Default::default()),
        );
        let buy_1 = BtcBuy::new(
            1,
            DateTime::parse_from_rfc3339("2025-04-20T10:45:57-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(0.5).unwrap(),
            ExchangeRate::new(USD, Decimal::from(60_000), Default::default()),
        );
        let buy_2 = BtcBuy::new(
            2,
            DateTime::parse_from_rfc3339("2025-04-30T08:30:33-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(2.0).unwrap(),
            ExchangeRate::new(USD, Decimal::from(40_000), Default::default()),
        );
        let btc_buy_table = [(buy_0.id, buy_0), (buy_1.id, buy_1), (buy_2.id, buy_2)]
            .into_iter()
            .collect();
        let btc_buy_datetime_table = [
            (buy_0.datetime, buy_0.id),
            (buy_1.datetime, buy_1.id),
            (buy_2.datetime, buy_2.id),
        ]
        .into_iter()
        .collect();

        (btc_buy_table, btc_buy_datetime_table)
    }

    fn calc_btc_sell_by_lots_in_order(
        id: BtcSellId,
        datetime: DateTime<Utc>,
        sold_btc: Amount,
        exchange_rate: ExchangeRate,
        btc_buy_table: &mut BTreeMap<BtcBuyId, BtcBuy>,
        buy_ids: &mut dyn Iterator<Item = &BtcBuyId>,
    ) -> BtcSell {
        let mut btc_lots_sold = Vec::<(BtcBuyId, Amount)>::new();
        let mut found_total = Amount::ZERO;

        while found_total < sold_btc {
            let diff = sold_btc - found_total;
            if let Some(buy_id) = &buy_ids.next() {
                let buy = btc_buy_table
                    .get_mut(&buy_id)
                    .expect("Buy not found in table");
                if buy.remaining_btc >= diff {
                    found_total += diff;
                    btc_lots_sold.push((buy.id, diff));
                    buy.remaining_btc -= diff;
                } else if buy.remaining_btc > Amount::ZERO {
                    found_total += buy.remaining_btc;
                    btc_lots_sold.push((buy.id, buy.remaining_btc));
                    buy.remaining_btc = Amount::ZERO;
                }
            }
        }
        BtcSell::new(
            id,
            datetime,
            sold_btc,
            exchange_rate,
            CostBasis::Lots(btc_lots_sold),
        )
    }

    fn calc_btc_sell_by_lots_average(
        id: BtcSellId,
        datetime: DateTime<Utc>,
        sold_btc: Amount,
        exchange_rate: ExchangeRate,
        btc_buy_table: &mut BTreeMap<BtcBuyId, BtcBuy>,
        buy_ids: &mut dyn Iterator<Item = &BtcBuyId>,
    ) -> BtcSell {
        let mut from: DateTime<Utc> = Utc::now();
        let mut to: DateTime<Utc> = Default::default();
        let mut btc_bought: Decimal = Default::default();
        let mut fiat_paid: Decimal = Default::default();

        buy_ids.for_each(|buy_id| {
            let btc_buy = btc_buy_table.get(&buy_id).unwrap();
            if btc_buy.datetime < from {
                from = btc_buy.datetime;
            } else if btc_buy.datetime > to {
                to = btc_buy.datetime;
            }
            let btc_amount = Decimal::from_f64(btc_buy.bought_btc.to_btc()).unwrap();
            btc_bought += btc_amount;
            fiat_paid += btc_amount * btc_buy.exchange_rate.rate;
        });
        let average_exchange_rate = ExchangeRate::new(
            exchange_rate.currency,
            fiat_paid / btc_bought,
            ExchangeRateSource::BtcBuysAverage,
        );

        let cost_basis = CostBasis::Average {
            from,
            to,
            exchange_rate: average_exchange_rate,
        };
        BtcSell::new(id, datetime, sold_btc, exchange_rate, cost_basis)
    }

    #[test]
    fn test_btc_sell_fifo() {
        let (mut btc_buy_table, btc_buy_datetime_table) = test_btc_buy_tables();

        let btc_sell_0_fifo = calc_btc_sell_by_lots_in_order(
            0,
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.25).unwrap(),
            ExchangeRate::new(USD, Decimal::from(65_000), ExchangeRateSource::default()),
            &mut btc_buy_table,
            &mut btc_buy_datetime_table.values(),
        );
        dbg!(&btc_sell_0_fifo);
        dbg!(&btc_buy_table);
    }

    #[test]
    fn test_btc_sell_lifo() {
        let (mut btc_buy_table, btc_buy_datetime_table) = test_btc_buy_tables();

        let btc_sell_0_lifo = calc_btc_sell_by_lots_in_order(
            0,
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.25).unwrap(),
            ExchangeRate::new(USD, Decimal::from(65_000), ExchangeRateSource::default()),
            &mut btc_buy_table,
            &mut btc_buy_datetime_table.values().rev(),
        );
        dbg!(&btc_sell_0_lifo);
        dbg!(&btc_buy_table);
    }

    #[test]
    fn test_btc_sell_average() {
        let (mut btc_buy_table, btc_buy_datetime_table) = test_btc_buy_tables();

        let btc_sell_0_average = calc_btc_sell_by_lots_average(
            0,
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.25).unwrap(),
            ExchangeRate::new(USD, Decimal::from(65_000), ExchangeRateSource::default()),
            &mut btc_buy_table,
            &mut btc_buy_datetime_table.values(),
        );
        dbg!(&btc_sell_0_average);
        dbg!(&btc_buy_table);
    }
}
