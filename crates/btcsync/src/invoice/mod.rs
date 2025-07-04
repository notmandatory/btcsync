// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod db;

use crate::config::BankConfig;
use crate::contact::{Contact, ContactService};
use crate::cost_basis::ExchangeRateSource;
use crate::invoice::Status::Sent;
use crate::invoice::db::InvoiceDb;
use bdk_wallet::bitcoin::Address;
use bdk_wallet::bitcoin::address::NetworkUnchecked;
use chrono::{DateTime, TimeDelta, Utc};
use nostr_sdk::prelude::Events;
use nostr_sdk::{PublicKey, ToBech32};
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::Zero;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::ops::Add;
use std::time::Duration;
use redb_derive::RedbSerdeValue;
use crate::ulid_id;

const AR_INVOICE_NUM_PREFIX: &str = "INV-";

pub(super) struct InvoiceService<'db> {
    db: InvoiceDb<'db>,
    contact_service: ContactService<'db>,
}

impl<'db> InvoiceService<'db> {
    pub fn new(db: &'db Database) -> Self {
        InvoiceService {
            db: InvoiceDb::new(db),
            contact_service: ContactService::new(db),
        }
    }

    pub fn insert_ar_invoice(&self, invoice: &Invoice) {
        self.db.insert_ar_invoice(invoice)
    }

    pub fn get_ar_invoices(&self) -> Vec<Invoice> {
        self.db.get_ar_invoices()
    }

    pub fn insert_ap_invoice(&self, invoice: &Invoice) {
        self.db.insert_ap_invoice(invoice)
    }

    pub fn get_ap_invoices(&self) -> Vec<Invoice> {
        self.db.get_ap_invoices()
    }

    pub fn get_ap_invoice<S: Into<String>>(
        &self,
        invoice_id: InvoiceId,
    ) -> Option<Invoice> {
        self.db.get_ap_invoice(invoice_id)
    }

    pub fn get_ap_invoice_by_address(&self, address: &Address) -> Option<Invoice> {
        self.db.get_ap_invoice_by_address(address)
    }

    pub fn get_ar_invoice_by_address(&self, address: &Address) -> Option<Invoice> {
        self.db.get_ar_invoice_by_address(address)
    }

    pub async fn send_ar_invoices(&self, id: &Contact, invoices: Vec<Invoice>, password: String) {
        let client = self.contact_service.nostr_client(id, password).await;
        // group invoices by buyer npubs and send in single event per buyer
        // also set status to sent, but don't persist until after sending
        let grouped_invoices = invoices.into_iter().fold(
            HashMap::new(),
            |mut acc: HashMap<PublicKey, Vec<Invoice>>, mut invoice| {
                invoice.set_status(Sent);
                acc.entry(invoice.buyer()).or_default().push(invoice);
                acc
            },
        );
        // send groups of invoices from seller to buyer
        for (buyer, ar_invoices) in grouped_invoices {
            let invoice_tags: Vec<String> = ar_invoices
                .iter()
                .map(|invoice| {
                    assert_eq!(invoice.seller(), id.npub());
                    format!(
                        "{}:{}",
                        id.npub().to_bech32().expect("failed to convert to bech32"),
                        invoice.id()
                    )
                })
                .collect::<Vec<_>>();
            let rumor_extra_tags = [
                nostr_sdk::Tag::custom(
                    nostr_sdk::TagKind::Custom("seller".into()),
                    [id.npub().to_bech32().expect("failed to convert to bech32")],
                ),
                nostr_sdk::Tag::custom(nostr_sdk::TagKind::Custom("invoices".into()), invoice_tags),
            ];
            let json_seller_invoices = serde_json::to_string(&(id, &ar_invoices)).unwrap();
            client
                .send_private_msg(buyer, json_seller_invoices, rumor_extra_tags)
                .await
                .expect("unable to send private msg");
            ar_invoices
                .iter()
                .for_each(|invoice| self.insert_ar_invoice(invoice));
        }
    }

    pub async fn sync_invoices(&self, id: &Contact, password: String) {
        let client = self.contact_service.nostr_client(id, password).await;
        let gift_wrap_filter = nostr_sdk::Filter::new()
            .pubkey(id.npub())
            .kind(nostr_sdk::Kind::GiftWrap);
        let events: Events = client
            .fetch_events(gift_wrap_filter, Duration::from_secs(60))
            .await
            .expect("unable to fetch events");

        for event in events {
            event.verify().expect("unable to verify event");
            match client.unwrap_gift_wrap(&event).await {
                Ok(nostr_sdk::prelude::UnwrappedGift { rumor, sender }) => {
                    //dbg!(&rumor.content);
                    let (seller, mut invoices): (Contact, Vec<Invoice>) =
                        serde_json::from_str(&rumor.content)
                            .expect("rumor can't be deserialized to invoices");
                    //dbg!(&seller);
                    assert_eq!(&seller.npub(), &sender);
                    self.contact_service.insert_event(&event);
                    self.contact_service.insert_contact(&seller);
                    //dbg!(&invoices);
                    invoices.iter_mut().for_each(|inv| {
                        assert_eq!(inv.seller(), sender);
                        //dbg!(&inv);
                        if inv.status() == Sent {
                            self.insert_ap_invoice(inv)
                        }
                    })
                }
                Err(e) => {
                    dbg!(e);
                }
            }
        }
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
            invoice.id(),
            invoice.status(),
            seller_name,
            buyer_name,
            invoice.date().date_naive(),
            invoice.due_date().date_naive(),
            invoice.total()
        )
    }
}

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

// TODO add payment terms for payment day or spot
// TODO track nostr events that correspond to change in invoice status

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
pub enum Status {
    New,
    // sent from seller to buyer
    Sent,
    // buyer received and send ack to seller
    Received,
    // btc payment seen with less than 6 confirmations
    BtcConfirming,
    // btc payment confirmed with 6 or more confirmations
    BtcConfirmed,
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
    pub fn new(
        seller: PublicKey,
        buyer: PublicKey,
        date: DateTime<Utc>,
        due_date: DueDate,
        payment_methods: Vec<PaymentMethod>,
        items: Vec<InvoiceItem>,
    ) -> Self {
        Invoice {
            id: InvoiceId::new(),
            status: Status::New,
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
        self.items.iter().map(|i| i.unit_price * i.quantity).sum()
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
