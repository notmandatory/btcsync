// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod coindesk;
mod db;

use self::coindesk::get_day_open;
use self::db::CostBasisDb;
use CostBasisMethod::{Average, Fifo, Lifo};
use bdk_wallet::bitcoin::Amount;
use chrono::{DateTime, Utc};
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};
use std::str::FromStr;

pub(super) struct CostBasisService<'db>(CostBasisDb<'db>);

impl<'db> CostBasisService<'db> {
    pub fn new(db: &'db Database) -> Self {
        CostBasisService(CostBasisDb::new(db))
    }

    pub fn get_day_open(
        &self,
        coindesk_apikey: &str,
        currency_code: CurrencyCode,
        date_time: DateTime<Utc>,
    ) -> Decimal {
        get_day_open(&self.0, coindesk_apikey, currency_code, date_time)
    }

    pub fn insert_day_open_prices(&self, prices: Vec<(DateTime<Utc>, Decimal)>) {
        self.0.insert_day_open_prices(prices)
    }

    pub fn get_btc_buy_with_ref(&self, reference: impl Into<String>) -> Option<BtcBuyId> {
        self.0.get_btc_buy_with_ref(reference)
    }

    pub fn get_btc_sell_with_ref(&self, reference: impl Into<String>) -> Option<BtcSellId> {
        self.0.get_btc_sell_with_ref(reference)
    }

    pub fn new_btc_buy(&self, btc_buy: BtcBuy) -> (BtcBuyId, BtcBuy) {
        self.0.new_btc_buy(btc_buy)
    }

    pub fn update_btc_buy(&self, id: BtcBuyId, btc_buy: BtcBuy) -> (BtcBuyId, BtcBuy) {
        self.0.update_btc_buy(id, btc_buy)
    }

    pub fn get_all_btc_buy(&self) -> Vec<(BtcBuyId, BtcBuy)> {
        self.0.get_all_btc_buy()
    }

    pub fn new_btc_sell(&self, btc_sell: BtcSell) -> (BtcSellId, BtcSell) {
        self.0.new_btc_sell(btc_sell)
    }

    pub fn get_btc_buy_in_order_for_amount(
        &self,
        amount: Amount,
        fifo: bool,
    ) -> Vec<(BtcBuyId, BtcBuy)> {
        self.0.get_btc_buy_in_order_for_amount(amount, fifo)
    }

    pub fn get_all_day_open(&self) -> Vec<(DateTime<Utc>, Decimal)> {
        self.0.get_all_day_open()
    }
}

pub fn calc_btc_sell_by_lots_in_order(
    datetime: DateTime<Utc>,
    amount: Amount,
    exchange_rate: ExchangeRate,
    reference: impl Into<String>,
    mut btc_buys: Vec<(BtcBuyId, BtcBuy)>,
) -> (Vec<(BtcBuyId, BtcBuy)>, BtcSell) {
    let mut btc_lots_sold = Vec::<(BtcBuyId, Amount, ExchangeRate)>::new();
    let mut found_total = Amount::ZERO;
    let mut btc_buys_iter = btc_buys.iter_mut();
    while found_total < amount {
        let diff = amount - found_total;
        if let Some((buy_id, btc_buy)) = btc_buys_iter.next() {
            if btc_buy.remaining_btc >= diff {
                found_total += diff;
                btc_lots_sold.push((*buy_id, diff, btc_buy.exchange_rate.clone()));
                btc_buy.remaining_btc -= diff;
            } else if btc_buy.remaining_btc > Amount::ZERO {
                found_total += btc_buy.remaining_btc;
                btc_lots_sold.push((
                    *buy_id,
                    btc_buy.remaining_btc,
                    btc_buy.exchange_rate.clone(),
                ));
                btc_buy.remaining_btc = Amount::ZERO;
            }
        }
    }

    (
        btc_buys,
        BtcSell::new(
            datetime,
            amount,
            exchange_rate,
            CostBasis::Lots(btc_lots_sold),
            reference.into(),
        ),
    )
}

pub fn calc_btc_sell_by_lots_average(
    datetime: DateTime<Utc>,
    sold_btc: Amount,
    exchange_rate: ExchangeRate,
    reference: impl Into<String>,
    all_btc_buys: Vec<(BtcBuyId, BtcBuy)>,
) -> BtcSell {
    let mut from: DateTime<Utc> = Utc::now();
    let mut to: DateTime<Utc> = Default::default();
    let mut btc_bought: Decimal = Default::default();
    let mut fiat_paid: Decimal = Default::default();

    all_btc_buys.iter().for_each(|(_btc_buy_id, btc_buy)| {
        if btc_buy.date_time < from {
            from = btc_buy.date_time;
        } else if btc_buy.date_time > to {
            to = btc_buy.date_time;
        }
        let btc_amount = Decimal::from_f64(btc_buy.bought_btc.to_btc()).unwrap();
        btc_bought += btc_amount;
        fiat_paid += btc_amount * btc_buy.exchange_rate.rate;
    });
    let average_exchange_rate = ExchangeRate::new(
        exchange_rate.currency,
        fiat_paid / btc_bought,
        ExchangeRateSource::Custom("Average of Buy Lots".to_string()),
    );

    let cost_basis = CostBasis::Average {
        from,
        to,
        exchange_rate: average_exchange_rate,
    };
    BtcSell::new(
        datetime,
        sold_btc,
        exchange_rate,
        cost_basis,
        reference.into(),
    )
}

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
    Fifo,
    Lifo,
    Average,
}

impl FromStr for CostBasisMethod {
    type Err = String;
    fn from_str(method: &str) -> Result<Self, Self::Err> {
        match method {
            "Fifo" => Ok(Fifo),
            "Lifo" => Ok(Lifo),
            "Average" => Ok(Average),
            _ => Err(format!("Invalid cost basis method: {}", method)),
        }
    }
}

pub type BtcBuyId = u32;

/// Used to track the fiat cost for BTC bought.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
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
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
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

#[cfg(test)]
mod test {
    use super::*;
    use crate::cost_basis::CurrencyCode::Usd;
    use redb::Database;
    use std::collections::VecDeque;
    use tempfile::NamedTempFile;

    pub fn test_btc_buys() -> VecDeque<(BtcBuyId, BtcBuy)> {
        let buy_0 = BtcBuy::new(
            DateTime::parse_from_rfc3339("2025-04-18T16:00:00-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.0).unwrap(),
            ExchangeRate::new(Usd, Decimal::from(50_000), Default::default()),
            "txid0".to_string(),
        );
        let buy_1 = BtcBuy::new(
            DateTime::parse_from_rfc3339("2025-04-20T10:45:57-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(0.5).unwrap(),
            ExchangeRate::new(Usd, Decimal::from(60_000), Default::default()),
            "txid1".to_string(),
        );
        let buy_2 = BtcBuy::new(
            DateTime::parse_from_rfc3339("2025-04-30T08:30:33-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(2.0).unwrap(),
            ExchangeRate::new(Usd, Decimal::from(40_000), Default::default()),
            "txid2".to_string(),
        );

        [(0, buy_0), (1, buy_1), (2, buy_2)].into()
    }

    fn test_database() -> Database {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        // setup database file
        Database::create(temp_db_file).expect("failed to create database")
    }

    #[test]
    fn test_btc_sell_fifo() {
        let db = test_database();
        let cost_basis_db = CostBasisDb::new(&db);
        test_btc_buys().iter().for_each(|(_btc_buy_id, btc_buy)| {
            cost_basis_db.new_btc_buy(btc_buy.clone());
        });
        let amount = Amount::from_btc(1.25).unwrap();
        let fifo_btc_buys_for_amount = cost_basis_db.get_btc_buy_in_order_for_amount(amount, true);
        let btc_sell_0_fifo = calc_btc_sell_by_lots_in_order(
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            amount,
            ExchangeRate::new(Usd, Decimal::from(65_000), ExchangeRateSource::default()),
            "test_spend_0",
            fifo_btc_buys_for_amount,
        );
        dbg!(&btc_sell_0_fifo);
    }

    #[test]
    fn test_btc_sell_lifo() {
        let db = test_database();
        let cost_basis_db = CostBasisDb::new(&db);
        test_btc_buys().iter().for_each(|(_btc_buy_id, btc_buy)| {
            cost_basis_db.new_btc_buy(btc_buy.clone());
        });
        let amount = Amount::from_btc(1.25).unwrap();
        let lifo_btc_buys_for_amount = cost_basis_db.get_btc_buy_in_order_for_amount(amount, false);
        let btc_sell_0_lifo = calc_btc_sell_by_lots_in_order(
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            amount,
            ExchangeRate::new(Usd, Decimal::from(65_000), ExchangeRateSource::default()),
            "test_spend_0",
            lifo_btc_buys_for_amount,
        );
        dbg!(&btc_sell_0_lifo);
    }

    #[test]
    fn test_btc_sell_average() {
        let db = test_database();
        let cost_basis_db = CostBasisDb::new(&db);
        test_btc_buys().iter().for_each(|(_btc_buy_id, btc_buy)| {
            cost_basis_db.new_btc_buy(btc_buy.clone());
        });
        let all_btc_buys = cost_basis_db.get_all_btc_buy();
        let btc_sell_0_average = calc_btc_sell_by_lots_average(
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.25).unwrap(),
            ExchangeRate::new(Usd, Decimal::from(65_000), ExchangeRateSource::default()),
            "test_spend_0",
            all_btc_buys,
        );
        dbg!(&btc_sell_0_average);
    }
}
