// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod db;

use bdk_wallet::bitcoin::Address;
use bdk_wallet::bitcoin::address::{NetworkChecked, NetworkUnchecked};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use serde::{Deserialize, Serialize};
use std::ops::Add;

pub use db::*;

pub type InvoiceId = u32;

/// An invoice is a formal document issued by a seller to a buyer, detailing the products or
/// services provided, their quantities, prices, and the total amount due for payment. It
/// typically includes payment terms, the seller's and buyer's contact information, and an
/// invoice number for reference.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct Invoice {
    // seller invoice number
    number: String,
    // the entity selling goods or services
    seller: String,
    // the entity buying goods or services
    buyer: String,
    // buyer's po number
    po_number: Option<String>,
    // memo to the buyer
    memo: Option<String>,
    // invoice date
    date: DateTime<Utc>,
    // due date
    due_date: DueDate,
    // all method percents must equal 1.0
    payment_methods: Vec<PaymentMethod>,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq, Clone)]
enum DueDate {
    #[default]
    OnReceipt,
    Exact(DateTime<Utc>),
    NetDays(u32),
}

impl Invoice {
    pub fn new<S: Into<String>>(
        number: S,
        seller: S,
        buyer: S,
        date: DateTime<Utc>,
        due_date: DueDate,
    ) -> Self {
        Invoice {
            number: number.into(),
            seller: seller.into(),
            buyer: buyer.into(),
            date,
            due_date,
            ..Default::default()
        }
    }

    pub fn set_number(&mut self, number: String) {
        self.number = number;
    }

    pub fn set_date(&mut self, date: DateTime<Utc>) {
        self.date = date;
    }

    pub fn set_due_date(&mut self, due_date: DueDate) {
        self.due_date = due_date;
    }

    pub fn set_payment_methods(&mut self, payment_methods: Vec<PaymentMethod>) {
        let percent_sum = payment_methods.iter().fold(Decimal::zero(), |mut acc, pm| {
            acc += match pm {
                PaymentMethod::Bitcoin { percent, .. } => percent,
                PaymentMethod::Wire { percent, .. } => percent,
            };
            acc
        });
        assert_eq!(
            percent_sum,
            Decimal::from(100),
            "payment_methods percents must equal 100%"
        );
        self.payment_methods = payment_methods;
    }

    pub fn set_memo<S: Into<String>>(&mut self, memo: S) {
        self.memo = Some(memo.into());
    }

    pub fn addresses(&self) -> Vec<Address<NetworkUnchecked>> {
        self.payment_methods
            .iter()
            .filter_map(|pm| match pm {
                PaymentMethod::Bitcoin { address, .. } => Some(address.clone()),
                PaymentMethod::Wire { .. } => None,
            })
            .collect()
    }

    pub fn due_date(&self) -> DateTime<Utc> {
        match self.due_date {
            DueDate::OnReceipt => self.date,
            DueDate::Exact(date) => date,
            DueDate::NetDays(days) => self.date.add(TimeDelta::days(days as i64)),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum PaymentMethod {
    // pay with bitcoin denominated in default fiat currency
    Bitcoin {
        // percent to pay with bitcoin
        percent: Decimal,
        // address to send btc percent payment to
        address: Address<NetworkUnchecked>,
    },
    // pay with default fiat currency by bank wire
    Wire {
        // percent to pay by wire
        percent: Decimal,
        routing: String,
        account: String,
    },
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct InvoiceItem {
    number: u32,
    quantity: Decimal,
    unit_price: Decimal,
    description: String,
}
