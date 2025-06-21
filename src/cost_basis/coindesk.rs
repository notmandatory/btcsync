// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{CostBasisService, CurrencyCode};
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use std::ops::Sub;

/// Get Coindesk BTC open price data for in a given currency
///
/// If the price data is missing, all day price quotes from current day to missing day are
/// retrieved and stored in the database.
pub fn get_day_open(
    cost_basis_service: &CostBasisService,
    coindesk_apikey: &str,
    currency: CurrencyCode,
    date_time: DateTime<Utc>,
) -> Decimal {
    let opt_day_open = cost_basis_service.get_day_open(date_time);
    if let Some(day_open) = opt_day_open {
        day_open
    } else {
        let days = Utc::now().sub(date_time).num_days() + 2;
        dbg!(days);
        assert!(days <= 2000, "days must be less than 2000");

        let url = format!(
            "https://data-api.coindesk.com/index/cc/v1/historical/days?market=cadli&limit={}&response_format=JSON&groups=OHLC&instrument=BTC-{:?}&to_ts={}",
            days,
            currency,
            Utc::now().timestamp()
        );
        //dbg!(&url);
        let send_result = ureq::get(url)
            .header("content-type", "application/json")
            .header("authorization", format!("Apikey {}", coindesk_apikey))
            .call();
        //dbg!(&send_result);
        let day_open_prices = send_result
            .unwrap()
            .body_mut()
            .read_json::<CoindeskHistoricalOhlcRequest>()
            .expect("CoindeskHistoricalOhlc request was unsuccessful")
            .data
            .into_iter()
            .map(|ohlc| (ohlc.timestamp, ohlc.open))
            .collect::<Vec<_>>();

        cost_basis_service.insert_day_open_prices(day_open_prices);
        cost_basis_service
            .get_day_open(date_time)
            .expect("Get day open price was unsuccessful")
    }
}

// see https://developers.coindesk.com/documentation/data-api/index_cc_v1_historical_days
// example query: https://data-api.coindesk.com/index/cc/v1/historical/days?market=cadli&instrument=BTC-USD&aggregate=1&fill=true&apply_mapping=true&response_format=JSON&groups=OHLC&to_ts=1746075600&limit=32
// requires api_key header or parameter
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
#[serde(rename_all = "UPPERCASE")]
pub struct CoindeskHistoricalOhlc {
    pub unit: String,
    #[serde(deserialize_with = "deserialize_unix_timestamp")]
    pub timestamp: DateTime<Utc>,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
}

fn deserialize_unix_timestamp<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    // Deserialize the Unix timestamp as an i64
    let unix_timestamp: i64 = Deserialize::deserialize(deserializer)?;
    // Convert the Unix timestamp to DateTime<Utc>
    Ok(Utc.timestamp_opt(unix_timestamp, 0).unwrap())
}

#[derive(Debug, Deserialize, PartialEq, Eq, Clone)]
#[serde(rename_all = "PascalCase")]
struct CoindeskHistoricalOhlcRequest {
    data: Vec<CoindeskHistoricalOhlc>,
    err: serde_json::Value,
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::config::Config;
    use crate::cost_basis::db::CostBasisDb;
    use redb::Database;
    use std::path::{Path, PathBuf};

    #[test]
    #[ignore] // this should go into an integration test suite
    fn test_get_coindesk_quote() {
        let config = Config::load("test_data/btcsync.toml");
        let db_file = Path::new("test_data/btcsync.redb").to_path_buf();
        let db = Database::open(&db_file).expect("database failed to open");
        let cost_basis_service = CostBasisService::new(&db);
        let existing_data = cost_basis_service.get_all_day_open();
        dbg!(&existing_data);
        let date_in_past = Utc.with_ymd_and_hms(2024, 1, 1, 12, 30, 0).unwrap();
        let open_price = get_day_open(
            &cost_basis_service,
            config.coindesk_apikey(),
            config.fiat("wallet1").currency,
            date_in_past,
        );
        dbg!(open_price);
    }
}
