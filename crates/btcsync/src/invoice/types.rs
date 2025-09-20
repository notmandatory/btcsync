// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::bitcoin::assume_checked;
use crate::catalog::types::CatalogItem;
use crate::config::BankConfig;
use crate::contact::types::ContactPurpose;
use crate::cost_basis::types::ExchangeRateSource;
use crate::ulid_id;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::Address;
use chrono::{DateTime, TimeDelta, Utc};
use nostr_sdk::PublicKey;
use redb_derive::RedbSerdeValue;
use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use serde::{Deserialize, Serialize};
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
    status: InvoiceStatus,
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
    // delivery method
    delivery_method: DeliveryMethod,
    // items
    items: Vec<InvoiceItem>,
}

// TODO add payment terms for payment day or spot
// TODO track nostr events that correspond to change in invoice status

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
pub enum InvoiceStatus {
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
        delivery_method: DeliveryMethod,
        items: Vec<InvoiceItem>,
    ) -> Self {
        Invoice {
            id: InvoiceId::new(),
            status: InvoiceStatus::New,
            seller_npub,
            buyer_npub,
            po_number: None,
            memo: None,
            date,
            due_date,
            payment_methods,
            delivery_method,
            items,
        }
    }

    pub fn id(&self) -> InvoiceId {
        self.id
    }

    pub fn status(&self) -> InvoiceStatus {
        self.status
    }

    pub fn set_status(&mut self, status: InvoiceStatus) {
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
    // pay with bitcoin denominated in default currency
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

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum DeliveryMethod {
    /// A physical address for shipping goods to.
    Address(ContactPurpose, String),
    /// Delivering Fiat as part of a currency exchange.
    Bank(BankConfig),
    /// Delivering Bitcoin as part of a currency exchange.
    #[serde(deserialize_with = "assume_checked")]
    Bitcoin(Address),
    /// For remote online services.
    Internet,
    /// Anything else.
    Other(String),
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

#[cfg(test)]
mod test {
    use super::*;
    use crate::cost_basis::types::BtcExchangeRate;
    use crate::cost_basis::types::CurrencyCode::{Btc, Usd};
    use nostr_sdk::Keys;
    use rust_decimal::prelude::FromPrimitive;
    use std::str::FromStr;

    #[test]
    fn make_usd_to_btc_exchange_invoice() {
        // exchange $100,000 USD for 0.87997184 BTC at 113,640.00 USD each
        let total_usd_amount = Usd.decimal_from_f64(100_000.00);
        let exchange_rate = BtcExchangeRate::new(Usd, Decimal::from_f32(113_640.00).unwrap());
        let exchange_fee_percent = Decimal::from_f64(0.01).unwrap();
        let usd_exchange_fee = total_usd_amount * exchange_fee_percent;
        let usd_amount = total_usd_amount - usd_exchange_fee;
        let btc_amount = exchange_rate.to_btc(usd_amount);

        let exchange_npub = Keys::generate().public_key;
        let exchange_bank = BankConfig {
            name: "exchange".to_string(),
            address: "".to_string(),
            routing_number: "".to_string(),
            swift_bic_code: None,
            account_holder_name: "".to_string(),
            account_number: "".to_string(),
            gl_account_number: 0,
        };

        let usd_to_btc_exchange_item = CatalogItem::new(
            exchange_npub,
            "USD-BTC-EXCHANGE",
            "BTC",
            exchange_rate.rate,
            format!("Buy BTC @ {} USD/BTC", exchange_rate.rate).as_str(),
        );
        let exchange_fee_item = CatalogItem::new(
            exchange_npub,
            "EXCHANGE-SERVICE-FEE",
            "USD",
            exchange_fee_percent,
            format!(
                "Service fee to purchase BTC @ {}%",
                exchange_fee_percent * Decimal::from(100).round()
            )
            .as_str(),
        );
        let client_npub = Keys::generate().public_key;
        let client_btc_address =
            Address::from_str("bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr")
                .unwrap()
                .assume_checked();

        let items = [
            InvoiceItem::new(btc_amount, &usd_to_btc_exchange_item),
            InvoiceItem::new(total_usd_amount, &exchange_fee_item),
        ]
        .to_vec();

        let exchange_invoice = Invoice::new(
            exchange_npub,
            client_npub,
            Utc::now(),
            DueDate::OnReceipt,
            [PaymentMethod::Wire {
                percent: Decimal::from_i32(100).unwrap(),
                bank_config: exchange_bank,
            }]
            .to_vec(),
            DeliveryMethod::Bitcoin(client_btc_address),
            items,
        );
        dbg!(exchange_invoice);
    }

    #[test]
    fn make_btc_to_usd_exchange_invoice() {
        // exchange 0.45 BTC at 110,554.00 USD each for 49,749.30 USD
        let total_btc_amount = Btc.decimal_from_f64(0.45);
        let exchange_rate = BtcExchangeRate::new(Usd, Decimal::from_f32(110_554.00).unwrap());
        let exchange_fee_percent = Decimal::from_f64(0.011).unwrap();
        let total_usd_amount = exchange_rate.from_btc(total_btc_amount);
        let usd_exchange_fee = total_usd_amount * exchange_fee_percent;

        let exchange_npub = Keys::generate().public_key;
        let exchange_btc_address =
            Address::from_str("bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr")
                .unwrap()
                .assume_checked();

        let btc_to_usd_exchange_item = CatalogItem::new(
            exchange_npub,
            "BTC-USD-EXCHANGE",
            "USD",
            Decimal::ONE,
            format!("Buy USD with BTC @ {} USD/BTC", exchange_rate.rate).as_str(),
        );
        let exchange_fee_item = CatalogItem::new(
            exchange_npub,
            "EXCHANGE-SERVICE-FEE",
            "USD",
            exchange_fee_percent,
            format!(
                "Service fee to purchase USD with BTC @ {}%",
                exchange_fee_percent * Decimal::from(100).round()
            )
            .as_str(),
        );
        let client_npub = Keys::generate().public_key;
        let client_bank = BankConfig {
            name: "client".to_string(),
            address: "".to_string(),
            routing_number: "".to_string(),
            swift_bic_code: None,
            account_holder_name: "".to_string(),
            account_number: "".to_string(),
            gl_account_number: 0,
        };

        let items = [
            InvoiceItem::new(
                total_usd_amount - usd_exchange_fee,
                &btc_to_usd_exchange_item,
            ),
            InvoiceItem::new(total_usd_amount, &exchange_fee_item),
        ]
        .to_vec();

        let exchange_invoice = Invoice::new(
            exchange_npub,
            client_npub,
            Utc::now(),
            DueDate::OnReceipt,
            [PaymentMethod::Bitcoin {
                percent: Decimal::from(100),
                address: exchange_btc_address,
                source: ExchangeRateSource::Fixed(exchange_rate),
            }]
            .to_vec(),
            DeliveryMethod::Bank(client_bank),
            items,
        );
        dbg!(exchange_invoice);
    }
}
