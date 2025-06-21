// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod db;

use crate::config::BankConfig;
use crate::contact::ContactService;
use crate::invoice::db::InvoiceDb;
use bdk_wallet::bitcoin::address::NetworkUnchecked;
use bdk_wallet::bitcoin::{Address, OutPoint};
use chrono::{DateTime, TimeDelta, Utc};
use nostr_sdk::{EventId, PublicKey};
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use serde::{Deserialize, Deserializer, Serialize};
use std::ops::Add;

pub(super) struct InvoiceService<'db>(InvoiceDb<'db>);

impl<'db> InvoiceService<'db> {
    pub fn new(db: &'db Database) -> Self {
        InvoiceService(InvoiceDb::new(db))
    }

    pub fn next_ar_invoice_number(&self, date: DateTime<Utc>) -> String {
        self.0.next_ar_invoice_number(date)
    }

    pub fn insert_ar_invoice(&self, invoice: &Invoice) {
        self.0.insert_ar_invoice(invoice)
    }

    pub fn get_ar_invoices(&self) -> Vec<Invoice> {
        self.0.get_ar_invoices()
    }

    pub fn insert_ap_invoice(&self, invoice: &Invoice) {
        self.0.insert_ap_invoice(invoice)
    }

    pub fn get_ap_invoices(&self) -> Vec<Invoice> {
        self.0.get_ap_invoices()
    }

    pub fn summary(&self, contact_service: &'db ContactService<'db>, invoice: &Invoice) {
        let seller_name = contact_service
            .get_contact(&invoice.seller)
            .map(|s| s.name())
            .unwrap_or_else(|| "Unknown".to_string());
        let buyer_name = contact_service
            .get_contact(&invoice.buyer)
            .map(|b| b.name())
            .unwrap_or_else(|| "Unknown".to_string());
        println!(
            "{}, Status:{:?}, Seller: {}, Buyer:{}, Date:{}, Due Date:{}, Total: {}",
            invoice.number,
            invoice.status,
            seller_name,
            buyer_name,
            invoice.date.date_naive(),
            invoice.due_date().date_naive(),
            invoice.total()
        )
    }
}

/// An invoice is a formal document issued by a seller to a buyer, detailing the products or
/// services provided, their quantities, prices, and the total amount due for payment. It
/// typically includes payment terms, the seller's and buyer's contact information, and an
/// invoice number for reference.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
#[non_exhaustive] // In the future private fields may be added, so force event construction with `Invoice::new`.
pub struct Invoice {
    // seller invoice number
    number: String,
    // status
    status: Status,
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
    // nostr event id and the new status it triggered
    events: Vec<(EventId, Status)>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum Status {
    New,
    // sent from seller to buyer
    Sent,
    // buyer received and send ack to seller
    Received,
    // seller voided and re-sent to buyer
    Void,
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
            status: Status::New,
            seller,
            buyer,
            po_number: None,
            memo: None,
            date,
            due_date,
            payment_methods,
            items,
            events: Vec::new(),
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
