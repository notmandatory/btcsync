// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use chrono::{DateTime, Utc};
use log::{debug, info};
use redb::{Database, ReadTransaction, ReadableTable, TableDefinition, WriteTransaction};
use rust_decimal::Decimal;
use std::path::PathBuf;

// DateTime<Utc> (unix timestamp) -> serialized Decimal
// Day open prices for BTC-<Base Currency>
const DAY_OPEN_TABLE: TableDefinition<i64, [u8; 16]> = TableDefinition::new("day_open_table");

pub struct Db(pub Database);

impl Db {
    pub fn new(database_file: PathBuf) -> Self {
        // setup database file
        info!("database: {}", &database_file.display());
        let db = Database::create(database_file).expect("failed to create database");
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        write_tx
            .open_table(DAY_OPEN_TABLE)
            .expect("failed to open day open table for write");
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
        dbg!("Inserting prices");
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
}
