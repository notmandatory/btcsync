// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod coindesk;
mod db;
pub mod types;

use self::coindesk::get_day_open;
use self::db::CostBasisDb;
use crate::bitcoin::TxStatus;
use crate::config::Config;
use crate::cost_basis::types::{
    BtcBuy, BtcBuyId, BtcExchangeRate, BtcSell, BtcSellId, CostBasis, CostBasisMethod,
    CurrencyCode, ExchangeRateSource,
};
use bdk_wallet::TxDetails;
use bdk_wallet::bitcoin::Amount;
use chrono::{DateTime, Utc};
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use std::sync::Arc;

pub(super) struct CostBasisService(CostBasisDb);

impl CostBasisService {
    pub fn new(db: Arc<Database>) -> Self {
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

    pub fn new_btc_buy(&self, btc_buy: &BtcBuy) {
        self.0.insert_btc_buy(btc_buy)
    }

    pub fn update_btc_buy(&self, btc_buy: &BtcBuy) {
        self.0.update_btc_buy(btc_buy)
    }

    pub fn get_all_btc_buy(&self) -> Vec<(BtcBuyId, BtcBuy)> {
        self.0.get_all_btc_buy()
    }

    pub fn new_btc_sell(&self, btc_sell: &BtcSell) {
        self.0.insert_btc_sell(btc_sell)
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

    pub fn add_buy_lot_from_tx(
        &self,
        config: &Config,
        wallet_name: &String,
        tx_status: &TxStatus,
        tx_details: &TxDetails,
    ) {
        let date_time = tx_status.date_time();
        let currency = config.fiat(wallet_name).currency;
        // TODO use exchange rate source
        let source = config.fiat(wallet_name).exchange_rate_source.clone();
        let coindesk_apikey = config.coindesk_apikey();
        // get exchange rate for date_time and rate source
        let rate = self.get_day_open(coindesk_apikey, currency, date_time);
        let exchange_rate = BtcExchangeRate { currency, rate };
        let txid_ref = tx_details.tx.compute_txid().to_string();
        let btc_buy = BtcBuy::new(
            date_time,
            tx_details.received,
            exchange_rate,
            source,
            txid_ref,
        );
        self.new_btc_buy(&btc_buy);
        println!("added btc_buy: {btc_buy:?}");
    }

    pub fn add_sell_lot_from_tx(
        &self,
        config: &Config,
        wallet_name: &String,
        tx_status: &TxStatus,
        tx_details: &TxDetails,
    ) {
        let date_time = tx_status.date_time();
        let currency = config.fiat(wallet_name).currency;
        // TODO use exchange rate source
        let source = config.fiat(wallet_name).exchange_rate_source.clone();
        let coindesk_apikey = config.coindesk_apikey();
        // get exchange rate for date_time and rate source
        let rate = self.get_day_open(coindesk_apikey, currency, date_time);
        let exchange_rate = BtcExchangeRate { currency, rate };
        let txid_ref = tx_details.tx.compute_txid().to_string();
        match config.fiat(wallet_name).cost_basis {
            CostBasisMethod::Fifo => {
                let fifo_btc_buys = self.get_btc_buy_in_order_for_amount(tx_details.sent, true);
                let (updated_btc_buys, btc_sell) = calc_btc_sell_by_lots_in_order(
                    date_time,
                    tx_details.sent,
                    exchange_rate,
                    source,
                    txid_ref,
                    fifo_btc_buys,
                );
                let new_btc_sell = self.new_btc_sell(&btc_sell);
                println!("added fifo btc_sell: {new_btc_sell:?}");
                updated_btc_buys
                    .into_iter()
                    .for_each(|(btc_buy_id, btc_buy)| {
                        let _updated_btc_buy = self.update_btc_buy(&btc_buy);
                        println!("updated btc_buy: {btc_buy_id}, {btc_buy:?}");
                    });
            }
            CostBasisMethod::Lifo => {
                let lifo_btc_buys = self.get_btc_buy_in_order_for_amount(tx_details.sent, false);
                let (updated_btc_buys, btc_sell) = calc_btc_sell_by_lots_in_order(
                    date_time,
                    tx_details.sent,
                    exchange_rate,
                    source,
                    txid_ref,
                    lifo_btc_buys,
                );
                let new_btc_sell = self.new_btc_sell(&btc_sell);
                println!("added lifo btc_sell: {new_btc_sell:?}");
                updated_btc_buys
                    .into_iter()
                    .for_each(|(btc_buy_id, btc_buy)| {
                        let _updated_btc_buy = self.update_btc_buy(&btc_buy);
                        println!("updated btc_buy: {btc_buy_id}, {btc_buy:?}");
                    });
            }
            CostBasisMethod::Average => {
                let all_btc_buys = self.get_all_btc_buy();
                let btc_sell = calc_btc_sell_by_lots_average(
                    date_time,
                    tx_details.sent,
                    exchange_rate,
                    txid_ref,
                    all_btc_buys,
                );
                self.new_btc_sell(&btc_sell);
                println!("added average btc_sell: {btc_sell:?}");
            }
        };
    }
}

pub fn calc_btc_sell_by_lots_in_order(
    datetime: DateTime<Utc>,
    amount: Amount,
    exchange_rate: BtcExchangeRate,
    source: ExchangeRateSource,
    reference: impl Into<String>,
    mut btc_buys: Vec<(BtcBuyId, BtcBuy)>,
) -> (Vec<(BtcBuyId, BtcBuy)>, BtcSell) {
    let mut btc_lots_sold = Vec::<(BtcBuyId, Amount, BtcExchangeRate)>::new();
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
            source,
            CostBasis::Lots(btc_lots_sold),
            reference.into(),
        ),
    )
}

pub fn calc_btc_sell_by_lots_average(
    datetime: DateTime<Utc>,
    sold_btc: Amount,
    exchange_rate: BtcExchangeRate,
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
    let average_exchange_rate =
        BtcExchangeRate::new(exchange_rate.currency, fiat_paid / btc_bought);

    let source = ExchangeRateSource::Custom("Average of Buy Lots".to_string());

    let cost_basis = CostBasis::Average {
        from,
        to,
        exchange_rate: average_exchange_rate,
    };
    BtcSell::new(
        datetime,
        sold_btc,
        exchange_rate,
        source,
        cost_basis,
        reference.into(),
    )
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::cost_basis::CurrencyCode::Usd;
    use redb::Database;
    use std::collections::VecDeque;
    use tempfile::NamedTempFile;

    pub fn test_btc_buys() -> VecDeque<BtcBuy> {
        let buy_0 = BtcBuy::new(
            DateTime::parse_from_rfc3339("2025-04-18T16:00:00-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.0).unwrap(),
            BtcExchangeRate::new(Usd, Decimal::from(50_000)),
            ExchangeRateSource::CoindeskDayOpen,
            "txid0".to_string(),
        );
        let buy_1 = BtcBuy::new(
            DateTime::parse_from_rfc3339("2025-04-20T10:45:57-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(0.5).unwrap(),
            BtcExchangeRate::new(Usd, Decimal::from(60_000)),
            ExchangeRateSource::CoindeskDayOpen,
            "txid1".to_string(),
        );
        let buy_2 = BtcBuy::new(
            DateTime::parse_from_rfc3339("2025-04-30T08:30:33-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(2.0).unwrap(),
            BtcExchangeRate::new(Usd, Decimal::from(40_000)),
            ExchangeRateSource::CoindeskDayOpen,
            "txid2".to_string(),
        );

        [buy_0, buy_1, buy_2].into()
    }

    fn test_database() -> Arc<Database> {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        // setup database file
        let db = Database::create(temp_db_file).expect("failed to create database");
        Arc::new(db)
    }

    #[test]
    fn test_btc_sell_fifo() {
        let db = test_database();
        let cost_basis_db = CostBasisDb::new(db);
        test_btc_buys().iter().for_each(|btc_buy| {
            cost_basis_db.insert_btc_buy(&btc_buy);
        });
        let amount = Amount::from_btc(1.25).unwrap();
        let fifo_btc_buys_for_amount = cost_basis_db.get_btc_buy_in_order_for_amount(amount, true);
        let btc_sell_0_fifo = calc_btc_sell_by_lots_in_order(
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            amount,
            BtcExchangeRate::new(Usd, Decimal::from(65_000)),
            ExchangeRateSource::CoindeskDayOpen,
            "test_spend_0",
            fifo_btc_buys_for_amount,
        );
        dbg!(&btc_sell_0_fifo);
    }

    #[test]
    fn test_btc_sell_lifo() {
        let db = test_database();
        let cost_basis_db = CostBasisDb::new(db);
        test_btc_buys().iter().for_each(|btc_buy| {
            cost_basis_db.insert_btc_buy(&btc_buy);
        });
        let amount = Amount::from_btc(1.25).unwrap();
        let lifo_btc_buys_for_amount = cost_basis_db.get_btc_buy_in_order_for_amount(amount, false);
        let btc_sell_0_lifo = calc_btc_sell_by_lots_in_order(
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            amount,
            BtcExchangeRate::new(Usd, Decimal::from(65_000)),
            ExchangeRateSource::CoindeskDayOpen,
            "test_spend_0",
            lifo_btc_buys_for_amount,
        );
        dbg!(&btc_sell_0_lifo);
    }

    #[test]
    fn test_btc_sell_average() {
        let db = test_database();
        let cost_basis_db = CostBasisDb::new(db);
        test_btc_buys().iter().for_each(|btc_buy| {
            cost_basis_db.insert_btc_buy(&btc_buy);
        });
        let all_btc_buys = cost_basis_db.get_all_btc_buy();
        let btc_sell_0_average = calc_btc_sell_by_lots_average(
            DateTime::parse_from_rfc3339("2025-05-05T09:40:40-05:00")
                .unwrap()
                .to_utc(),
            Amount::from_btc(1.25).unwrap(),
            BtcExchangeRate::new(Usd, Decimal::from(65_000)),
            "test_spend_0",
            all_btc_buys,
        );
        dbg!(&btc_sell_0_average);
    }
}
