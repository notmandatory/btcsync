// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::fiat::{BtcBuy, BtcBuyId, BtcSell, BtcSellId};
use bdk_wallet::bitcoin::Amount;
use chrono::{DateTime, Utc};
use log::{debug, info};
use redb::{Database, ReadOnlyTable, ReadableTable, TableDefinition};
use rust_decimal::Decimal;
use std::path::PathBuf;

// DateTime<Utc> (unix timestamp) -> serialized Decimal
// Day open prices for BTC-<Base Currency>
const DAY_OPEN_TABLE: TableDefinition<i64, [u8; 16]> = TableDefinition::new("day_open_table");

// BtcBuyId should follow chronological order of transactions
const BTC_BUY_ID_TABLE: TableDefinition<BtcBuyId, BtcBuy> =
    TableDefinition::new("btc_buy_id_table");

const BTC_BUY_REF_TABLE: TableDefinition<String, BtcBuyId> =
    TableDefinition::new("btc_buy_ref_table");

const BTC_SELL_ID_TABLE: TableDefinition<BtcSellId, BtcSell> =
    TableDefinition::new("btc_sell_id_table");
const BTC_SELL_REF_TABLE: TableDefinition<String, BtcSellId> =
    TableDefinition::new("btc_sell_ref_table");

pub struct Db(pub Database);

impl Db {
    pub fn new(database_file: PathBuf) -> Self {
        // setup database file
        info!("database: {}", &database_file.display());
        let db = Database::create(database_file).expect("failed to create database");
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        write_tx
            .open_table(DAY_OPEN_TABLE)
            .expect("failed to open day open table for write");
        write_tx
            .open_table(BTC_BUY_REF_TABLE)
            .expect("failed to open btc buy ref table for write");
        write_tx
            .open_table(BTC_SELL_REF_TABLE)
            .expect("failed to open btc sell ref table for write");
        write_tx.commit().expect("failed to commit write");
        Db(db)
    }

    pub fn get_all_day_open(&self) -> Vec<(DateTime<Utc>, Decimal)> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let day_open_table = read_tx
            .open_table(DAY_OPEN_TABLE)
            .expect("failed to open day open table for read");

        day_open_table
            .iter()
            .expect("failed to get day prices")
            .map(|result| result.unwrap())
            .map(|(dt_ag, p_ag)| (dt_ag.value(), p_ag.value()))
            .map(|(ts, p)| {
                (
                    DateTime::from_timestamp(ts, 0).expect("invalid timestamp"),
                    Decimal::deserialize(p),
                )
            })
            .collect::<Vec<_>>()
    }

    pub fn get_day_open(&self, date_time: DateTime<Utc>) -> Option<Decimal> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let day_open_table = read_tx
            .open_table(DAY_OPEN_TABLE)
            .expect("failed to open day open table for read");

        let day_timestamp = date_time
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .expect("failed to get day timestamp")
            .and_utc()
            .timestamp();
        //dbg!(DateTime::from_timestamp(day_timestamp, 0));

        day_open_table
            .get(day_timestamp)
            .expect("failed to get day price")
            .map(|ag| ag.value())
            .map(|price_buf| Decimal::deserialize(price_buf))
    }

    pub fn insert_day_open_prices(&self, prices: Vec<(DateTime<Utc>, Decimal)>) {
        //dbg!("Inserting prices");
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let mut day_open_table = write_tx
                .open_table(DAY_OPEN_TABLE)
                .expect("failed to open day open table for write");
            prices.into_iter().for_each(|(date_time, price)| {
                let day_timestamp = date_time
                    .date_naive()
                    .and_hms_opt(0, 0, 0)
                    .expect("failed to get day timestamp")
                    .and_utc()
                    .timestamp();
                assert_eq!(day_timestamp, date_time.timestamp());
                let found = day_open_table
                    .insert(day_timestamp, price.serialize())
                    .expect("failed to insert day price");
                if let Some(price_buf) = found {
                    let price = Decimal::deserialize(price_buf.value());
                    debug!("duplicate inserted day: {}, price: {}", date_time, price);
                }
            });
        }
        write_tx.commit().expect("failed to commit write");
    }

    /// Create new BTC buy lot.
    pub fn new_btc_buy(&self, btc_buy: BtcBuy) -> (BtcBuyId, BtcBuy) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let new_id = {
            let mut btc_buy_id_table = write_tx
                .open_table(BTC_BUY_ID_TABLE)
                .expect("failed to open btc buy id table for write");

            let mut btc_buy_ref_table = write_tx
                .open_table(BTC_BUY_REF_TABLE)
                .expect("failed to open btc buy ref table for write");

            // get next id
            let new_id = btc_buy_id_table
                .last()
                .expect("failed to get last btc buy")
                .map(|(id_ag, _)| id_ag.value() + 1)
                .unwrap_or_default();
            assert!(
                btc_buy_id_table
                    .insert(new_id, &btc_buy)
                    .expect("failed to insert btc buy")
                    .is_none(),
                "new btc buy with id already exists"
            );

            assert!(
                btc_buy_ref_table
                    .insert(&btc_buy.reference, &new_id)
                    .expect("failed to insert new btc buy ref")
                    .is_none(),
                "new btc buy ref already exists"
            );
            new_id
        };
        write_tx.commit().expect("failed to commit write");
        (new_id, btc_buy)
    }

    /// Update existing BTC buy lot. Returns original BTC buy lot.
    pub fn update_btc_buy(&self, id: BtcBuyId, btc_buy: BtcBuy) -> (BtcBuyId, BtcBuy) {
        dbg!("Inserting buy btc");
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let orig = {
            let mut btc_buy_id_table = write_tx
                .open_table(BTC_BUY_ID_TABLE)
                .expect("failed to open btc buy id table for write");

            let orig_btc_buy = btc_buy_id_table
                .insert(id, &btc_buy)
                .expect("failed to insert updated btc buy")
                .expect("original btc buy didn't exist")
                .value();

            // update ref if changed
            if btc_buy.reference != orig_btc_buy.reference {
                let mut btc_buy_ref_table = write_tx
                    .open_table(BTC_BUY_REF_TABLE)
                    .expect("failed to open btc buy ref table for write");
                btc_buy_ref_table
                    .remove(&orig_btc_buy.reference)
                    .expect("failed to remove btc buy ref")
                    .expect("original btc buy ref didn't exist");
                assert!(
                    btc_buy_ref_table
                        .insert(btc_buy.reference, id)
                        .expect("failed to insert updated btc buy ref")
                        .is_none(),
                    "update btc buy ref already exists"
                );
            }
            (id, orig_btc_buy)
        };
        write_tx.commit().expect("failed to commit write");
        orig
    }

    pub fn get_btc_buy_with_ref(&self, reference: impl Into<String>) -> Option<BtcBuyId> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin write transaction");
        let btc_buy_ref_table = read_tx
            .open_table(BTC_BUY_REF_TABLE)
            .expect("failed to open btc sell ref table for reading");

        btc_buy_ref_table
            .get(&reference.into())
            .expect("failed to get btc buy with reference")
            .map(|id| id.value())
    }

    /// Create new BTC sell lot.
    pub fn new_btc_sell(&self, btc_sell: BtcSell) -> (BtcSellId, BtcSell) {
        dbg!("Inserting buy btc");
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let new_id = {
            let mut btc_sell_id_table = write_tx
                .open_table(BTC_SELL_ID_TABLE)
                .expect("failed to open btc sell id table for write");

            let mut btc_sell_ref_table = write_tx
                .open_table(BTC_SELL_REF_TABLE)
                .expect("failed to open btc sell ref table for write");

            // get next id
            let new_id = btc_sell_id_table
                .last()
                .expect("failed to get last btc sell")
                .map(|(id_ag, _)| id_ag.value() + 1)
                .unwrap_or_default();
            dbg!(&new_id);
            assert!(
                btc_sell_id_table
                    .insert(new_id, &btc_sell)
                    .expect("failed to insert btc sell")
                    .is_none(),
                "new btc sell with id already exists"
            );

            assert!(
                btc_sell_ref_table
                    .insert(&btc_sell.reference, &new_id)
                    .expect("failed to insert new btc sell ref")
                    .is_none(),
                "new btc sell ref already exists"
            );
            new_id
        };
        write_tx.commit().expect("failed to commit write");
        (new_id, btc_sell)
    }

    /// Update existing BTC sell lot. Returns original BTC sell lot.
    pub fn update_btc_sell(&self, id: BtcSellId, btc_sell: BtcSell) -> (BtcSellId, BtcSell) {
        dbg!("Inserting buy btc");
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        let orig = {
            let mut btc_sell_id_table = write_tx
                .open_table(BTC_SELL_ID_TABLE)
                .expect("failed to open btc sell id table for write");

            let orig_btc_sell = btc_sell_id_table
                .insert(id, &btc_sell)
                .expect("failed to insert updated btc sell")
                .expect("original btc sell didn't exist")
                .value();

            // update ref if changed
            if btc_sell.reference != orig_btc_sell.reference {
                let mut btc_sell_ref_table = write_tx
                    .open_table(BTC_SELL_REF_TABLE)
                    .expect("failed to open btc sell ref table for write");
                btc_sell_ref_table
                    .remove(&orig_btc_sell.reference)
                    .expect("failed to remove btc sell ref")
                    .expect("original btc sell ref didn't exist");
                assert!(
                    btc_sell_ref_table
                        .insert(btc_sell.reference, id)
                        .expect("failed to insert updated btc sell ref")
                        .is_none(),
                    "update btc sell ref already exists"
                );
            }
            (id, orig_btc_sell)
        };
        write_tx.commit().expect("failed to commit write");
        orig
    }

    pub fn get_btc_sell_with_ref(&self, reference: impl Into<String>) -> Option<BtcSellId> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin write transaction");
        let btc_sell_ref_table = read_tx
            .open_table(BTC_SELL_REF_TABLE)
            .expect("failed to open btc sell ref table for reading");

        btc_sell_ref_table
            .get(&reference.into())
            .expect("failed to get btc sell with reference")
            .map(|id| id.value())
    }

    /// Get BTC buy lots in order with sum of remaining amounts greater or equal to an amount.
    pub fn get_btc_buy_in_order_for_amount(
        &self,
        amount: Amount,
        fifo: bool,
    ) -> Vec<(BtcBuyId, BtcBuy)> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin write transaction");

        let btc_buy_id_table = read_tx
            .open_table(BTC_BUY_ID_TABLE)
            .expect("failed to open btc buy id table for write");

        let mut btc_buy_iter = if fifo {
            Box::new(self.btc_buy_iter(&btc_buy_id_table))
                as Box<dyn Iterator<Item = (BtcBuyId, BtcBuy)>>
        } else {
            Box::new(self.btc_buy_iter(&btc_buy_id_table).rev())
                as Box<dyn Iterator<Item = (BtcBuyId, BtcBuy)>>
        };

        let mut selected = Vec::new();
        let mut selected_amount = Amount::ZERO;
        while selected_amount < amount {
            let btc_buy = btc_buy_iter.next().expect("btc buy id not found");

            selected_amount += btc_buy.1.remaining_btc;
            selected.push(btc_buy);
        }
        selected
    }

    /// Get all BTC buy lots.
    pub fn get_all_btc_buy(&self) -> Vec<(BtcBuyId, BtcBuy)> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin write transaction");

        let btc_buy_id_table = read_tx
            .open_table(BTC_BUY_ID_TABLE)
            .expect("failed to open btc buy id table for write");

        self.btc_buy_iter(&btc_buy_id_table).rev().collect()
    }

    fn btc_buy_iter(
        &self,
        btc_buy_id_table: &ReadOnlyTable<BtcBuyId, BtcBuy>,
    ) -> impl Sized + DoubleEndedIterator<Item = (BtcBuyId, BtcBuy)> {
        btc_buy_id_table
            .iter()
            .expect("failed to get iter for btc buy datetime")
            .map(|result| {
                let (buy_id_ag, buy) = result.expect("failed to get btc buy id multimap");
                (buy_id_ag.value(), buy.value())
            })
    }
}

// impl Redb traits

impl redb::Value for BtcBuy {
    type SelfType<'a> = BtcBuy;
    type AsBytes<'a> = Vec<u8>;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn from_bytes<'a>(value_bytes: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        ciborium::from_reader(value_bytes).expect("Failed to deserialize value")
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        let mut serialized = Vec::<u8>::new();
        ciborium::into_writer(value, &mut serialized).expect("Failed to serialize value");
        serialized
    }

    fn type_name() -> redb::TypeName {
        redb::TypeName::new(stringify!(BtcBuy))
    }
}

impl redb::Value for BtcSell {
    type SelfType<'a> = BtcSell;
    type AsBytes<'a> = Vec<u8>;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn from_bytes<'a>(value_bytes: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        ciborium::from_reader(value_bytes).expect("Failed to deserialize value")
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        let mut serialized = Vec::<u8>::new();
        ciborium::into_writer(value, &mut serialized).expect("Failed to serialize value");
        serialized
    }

    fn type_name() -> redb::TypeName {
        redb::TypeName::new(stringify!(BtcSell))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::fiat::test::test_btc_buys;
    use crate::fiat::{CostBasis, CurrencyCode, ExchangeRate, ExchangeRateSource};
    use tempfile::NamedTempFile;

    #[test]
    fn test_insert_get_btc_buy() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Db::new(temp_db_file);
        let mut test_btc_buys = test_btc_buys();
        test_btc_buys.iter().for_each(|(_btc_buy_id, btc_buy)| {
            db.new_btc_buy(btc_buy.clone());
            let btc_buy_ref = db.get_btc_buy_with_ref(&btc_buy.reference);
            assert!(btc_buy_ref.is_some());
        });
        dbg!(db.get_all_btc_buy());
        dbg!(db.get_btc_buy_in_order_for_amount(Amount::from_btc(1.25).unwrap(), false));
        dbg!(db.get_btc_buy_in_order_for_amount(Amount::from_btc(1.25).unwrap(), true));
    }

    #[test]
    fn test_insert_get_btc_sell() {
        let temp_db_file = NamedTempFile::new()
            .expect("Failed to create named temp file")
            .into_temp_path()
            .to_path_buf();
        let db = Db::new(temp_db_file);
        let btc_sell = BtcSell::new(
            Utc::now(),
            Amount::from_btc(1.25).unwrap(),
            ExchangeRate::new(
                CurrencyCode::USD,
                Decimal::from(80_000),
                ExchangeRateSource::CoindeskDayOpen,
            ),
            CostBasis::Average {
                from: Utc::now(),
                to: Utc::now(),
                exchange_rate: ExchangeRate::new(
                    CurrencyCode::USD,
                    Decimal::from(60_000),
                    ExchangeRateSource::CoindeskDayOpen,
                ),
            },
            "Test Sell".into(),
        );
        let (btc_sell_id, btc_sell) = db.new_btc_sell(btc_sell);
        let btc_sell_ref = db.get_btc_sell_with_ref(&btc_sell.reference);
        assert!(btc_sell_ref.is_some());
        let btc_sell_missing_ref = db.get_btc_sell_with_ref("missing ref");
        assert!(btc_sell_missing_ref.is_none());
    }
}
