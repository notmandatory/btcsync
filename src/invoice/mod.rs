// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod db;

use crate::config::BankConfig;
use bdk_wallet::bitcoin::Address;
use bdk_wallet::bitcoin::address::{NetworkChecked, NetworkUnchecked};
use chrono::{DateTime, TimeDelta, Utc};
pub use db::*;
use nostr_sdk::{PublicKey, ToBech32};
use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use serde::{Deserialize, Deserializer, Serialize};
use std::ops::Add;

/// An invoice is a formal document issued by a seller to a buyer, detailing the products or
/// services provided, their quantities, prices, and the total amount due for payment. It
/// typically includes payment terms, the seller's and buyer's contact information, and an
/// invoice number for reference.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct Invoice {
    // seller invoice number
    number: String,
    // the entity selling goods or services
    seller: PublicKey,
    // the entity buying goods or services
    buyer: PublicKey,
    // buyer's po number
    po_number: Option<String>,
    // memo to the buyer
    memo: Option<String>,
    // invoice date
    date: DateTime<Utc>,
    // due date
    due_date: DueDate,
    // all method percents must equal 100.0
    payment_methods: Vec<PaymentMethod>,
    // items
    items: Vec<InvoiceItem>,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum DueDate {
    #[default]
    OnReceipt,
    Exact(DateTime<Utc>),
    NetDays(u32),
}

impl Invoice {
    pub fn new<S: Into<String>>(
        number: S,
        seller: PublicKey,
        buyer: PublicKey,
        date: DateTime<Utc>,
        due_date: DueDate,
        payment_methods: Vec<PaymentMethod>,
        items: Vec<InvoiceItem>,
    ) -> Self {
        Invoice {
            number: number.into(),
            seller,
            buyer,
            po_number: None,
            memo: None,
            date,
            due_date,
            payment_methods,
            items,
        }
    }

    pub fn number(&self) -> &str {
        &self.number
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

    pub fn set_po_number<S: Into<String>>(&mut self, po_number: S) {
        self.po_number = Some(po_number.into());
    }

    pub fn set_memo<S: Into<String>>(&mut self, memo: S) {
        self.memo = Some(memo.into());
    }

    pub fn seller(&self) -> PublicKey {
        self.seller
    }

    pub fn buyer(&self) -> PublicKey {
        self.buyer
    }

    pub fn addresses(&self) -> Vec<Address> {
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

    pub fn total(&self) -> Decimal {
        self.items.iter().map(|i| i.unit_price * i.quantity).sum()
    }

    pub fn summary(&self) {
        println!(
            "{}, Seller: {}, Buyer:{}, Date:{}, Due Date:{}, Total: {}",
            self.number,
            self.seller.to_bech32().unwrap(),
            self.buyer.to_bech32().unwrap(),
            self.date.date_naive(),
            self.due_date().date_naive(),
            self.total()
        )
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum PaymentMethod {
    // pay with bitcoin denominated in default fiat currency
    Bitcoin {
        // percent to pay with bitcoin
        percent: Decimal,
        // address to send btc percent payment to
        #[serde(deserialize_with = "assume_checked")]
        address: Address,
    },
    // pay with default fiat currency by bank wire
    Wire {
        // percent to pay by wire
        percent: Decimal,
        // bank wire details
        bank_config: BankConfig,
    },
}

// TODO shouldn't need this or should be actually checked
fn assume_checked<'de, D>(deserializer: D) -> Result<Address, D::Error>
where
    D: Deserializer<'de>,
{
    let address_unchecked: Address<NetworkUnchecked> =
        Address::<NetworkUnchecked>::deserialize(deserializer)?;
    let address_checked = address_unchecked.assume_checked();
    Ok(address_checked)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct InvoiceItem {
    quantity: Decimal,
    units: String,
    // price in base currency
    unit_price: Decimal,
    description: String,
}

impl InvoiceItem {
    pub fn new<S: Into<String>>(
        quantity: Decimal,
        units: S,
        unit_price: Decimal,
        description: S,
    ) -> Self {
        InvoiceItem {
            quantity,
            units: units.into(),
            unit_price,
            description: description.into(),
        }
    }
}
