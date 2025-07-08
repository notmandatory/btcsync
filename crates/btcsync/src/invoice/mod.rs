// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod db;
pub mod types;

use crate::contact::ContactService;
use crate::contact::types::Contact;
pub use crate::invoice::types::{Invoice, InvoiceId};
use bdk_wallet::bitcoin::Address;
use db::InvoiceDb;
use nostr_sdk::prelude::Events;
use nostr_sdk::{PublicKey, ToBech32};
use redb::Database;
use std::collections::HashMap;
use std::time::Duration;
use types::Status::Sent;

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

    pub fn get_ap_invoice<S: Into<String>>(&self, invoice_id: InvoiceId) -> Option<Invoice> {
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
            .fetch_events(gift_wrap_filter, Duration::from_secs(5))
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
            .get_contact(&invoice.seller())
            .map(|s| s.name())
            .unwrap_or_else(|| "Unknown".to_string());
        let buyer_name = contact_service
            .get_contact(&invoice.buyer())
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
