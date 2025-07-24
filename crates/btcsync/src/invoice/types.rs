// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::catalog::types::CatalogItem;
use crate::config::BankConfig;
use crate::cost_basis::types::ExchangeRateSource;
use crate::ulid_id;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::Address;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::address::NetworkUnchecked;
use chrono::{DateTime, TimeDelta, Utc};
use nostr_sdk::PublicKey;
use redb_derive::RedbSerdeValue;
use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use serde::{Deserialize, Deserializer, Serialize};
use std::ops::Add;

ulid_id!(InvoiceId);

/// An invoice is a formal document issued by a seller to a buyer, detailing the products or
/// services provided, their quantities, prices, and the total amount due for payment. It
/// typically includes payment terms, the seller's and buyer's contact information, and an
/// invoice number for reference.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, RedbSerdeValue)]
#[non_exhaustive] // In the future private fields may be added, so force event construction with `Invoice::new`.
pub struct Invoice {
    // seller invoice id
    id: InvoiceId,
    // status
    status: Status,
    // the entity selling goods or services
    seller_npub: PublicKey,
    // the entity buying goods or services
    buyer_npub: PublicKey,
    // buyer's po number
    po_number: Option<String>,
    // memo from seller
    memo: Option<String>,
    // invoice date and time
    date: DateTime<Utc>,
    // due date
    due_date: DueDate,
    // all method percents must equal 100.0
    payment_methods: Vec<PaymentMethod>,
    // items
    items: Vec<InvoiceItem>,
}

// TODO add payment terms for payment day or spot
// TODO track nostr events that correspond to change in invoice status

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
pub enum Status {
    New,
    /// Posted to gl accounts. AP invoices must first be Sent, AR invoices must be New.
    Posted,
    /// Sent from seller to buyer via Nostr. Must be Posted before sending.
    Sent,
    /// Buyer received and send ACK to seller via Nostr. // TODO
    Received,
    /// Seller voided invoice.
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
    pub fn new(
        seller_npub: PublicKey,
        buyer_npub: PublicKey,
        date: DateTime<Utc>,
        due_date: DueDate,
        payment_methods: Vec<PaymentMethod>,
        items: Vec<InvoiceItem>,
    ) -> Self {
        Invoice {
            id: InvoiceId::new(),
            status: Status::New,
            seller_npub,
            buyer_npub,
            po_number: None,
            memo: None,
            date,
            due_date,
            payment_methods,
            items,
        }
    }

    pub fn id(&self) -> InvoiceId {
        self.id
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn set_status(&mut self, status: Status) {
        self.status = status;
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

    pub fn payment_methods(&self) -> Vec<PaymentMethod> {
        self.payment_methods.clone()
    }

    pub fn set_po_number<S: Into<String>>(&mut self, po_number: S) {
        self.po_number = Some(po_number.into());
    }

    pub fn set_memo<S: Into<String>>(&mut self, memo: S) {
        self.memo = Some(memo.into());
    }

    pub fn seller_npub(&self) -> PublicKey {
        self.seller_npub
    }

    pub fn buyer_npub(&self) -> PublicKey {
        self.buyer_npub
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

    pub fn date(&self) -> DateTime<Utc> {
        self.date
    }

    pub fn due_date(&self) -> DateTime<Utc> {
        match self.due_date {
            DueDate::OnReceipt => self.date,
            DueDate::Exact(date) => date,
            DueDate::NetDays(days) => self.date.add(TimeDelta::days(days as i64)),
        }
    }

    pub fn items(&self) -> Vec<InvoiceItem> {
        self.items.clone()
    }

    pub fn total(&self) -> Decimal {
        self.items
            .iter()
            .map(|i| i.catalog_item.unit_price() * i.quantity)
            .sum()
    }

    pub fn payment_method_total(&self) -> Vec<PaymentMethod> {
        self.payment_methods.clone()
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum PaymentMethod {
    // pay with bitcoin denominated in default fiat currency
    Bitcoin {
        // percent to pay with bitcoin, from 0 to 100
        percent: Decimal,
        // address to send btc percent payment to
        #[serde(deserialize_with = "assume_checked")]
        address: Address,
        // Source of exchange rate
        source: ExchangeRateSource,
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

/// Invoice item
///
/// All values except quantity are copied from the latest catalog item.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct InvoiceItem {
    /// quantity of items
    quantity: Decimal,
    /// copy of current catalog item
    catalog_item: CatalogItem,
}

impl InvoiceItem {
    pub fn new(quantity: Decimal, catalog_item: &CatalogItem) -> Self {
        InvoiceItem {
            quantity,
            catalog_item: catalog_item.clone(),
        }
    }

    pub fn quantity(&self) -> Decimal {
        self.quantity
    }

    pub fn catalog_item(&self) -> &CatalogItem {
        &self.catalog_item
    }
}

#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, Clone, Eq, PartialEq)]
pub enum InvoiceType {
    /// Accounts receivable.
    AR,
    /// Accounts payable.
    AP,
}
