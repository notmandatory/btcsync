// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod cli;
mod db;
pub mod types;

use crate::account::AccountService;
use crate::account::types::{Account, AccountEntry, AccountType, SourceModule};
use crate::catalog::CatalogService;
use crate::contact::ContactService;
use crate::contact::types::Contact;
use crate::invoice::types::InvoiceItem;
use crate::invoice::types::Status::Posted;
pub use crate::invoice::types::{Invoice, InvoiceId};
use bdk_wallet::bitcoin::Address;
use db::InvoiceDb;
use nostr_sdk::prelude::Events;
use nostr_sdk::{PublicKey, ToBech32};
use redb::Database;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::ops::Neg;
use std::sync::Arc;
use std::time::Duration;
use types::Status::Sent;

pub(super) struct InvoiceService {
    db: InvoiceDb,
    account_service: AccountService,
    contact_service: ContactService,
    catalog_service: CatalogService,
}

impl InvoiceService {
    pub fn new(db: Arc<Database>) -> Self {
        InvoiceService {
            db: InvoiceDb::new(db.clone()),
            account_service: AccountService::new(db.clone()),
            contact_service: ContactService::new(db.clone()),
            catalog_service: CatalogService::new(db),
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
        seller_npub: PublicKey,
        invoice_id: InvoiceId,
    ) -> Option<Invoice> {
        self.db.get_ap_invoice(seller_npub, invoice_id)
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
                acc.entry(invoice.buyer_npub()).or_default().push(invoice);
                acc
            },
        );
        // send groups of invoices from seller to buyer
        for (buyer_id, ar_invoices) in grouped_invoices {
            let invoice_tags: Vec<String> = ar_invoices
                .iter()
                .map(|invoice| {
                    assert_eq!(invoice.seller_npub(), id.npub());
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
            let buyer_npub = self
                .contact_service
                .get_contact(&buyer_id)
                .expect("buyer not found")
                .npub();
            client
                .send_private_msg(buyer_npub, json_seller_invoices, rumor_extra_tags)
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
                        let seller_npub = self
                            .contact_service
                            .get_contact(&inv.seller_npub())
                            .expect("seller not found")
                            .npub();
                        assert_eq!(seller_npub, sender);
                        //dbg!(&inv);
                        if inv.status() == Sent {
                            // insert catalog items without gl account ids
                            // TODO user must add item expense gl account (if missing) before
                            // posting invoices TODO user should approve
                            // changes in catalog
                            inv.items()
                                .iter()
                                .map(|i| i.catalog_item())
                                .for_each(|item| {
                                    self.catalog_service.insert_item(item);
                                });

                            // insert invoice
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

    pub fn summary(&self, invoice: &Invoice) {
        let seller_name = self
            .contact_service
            .get_contact(&invoice.seller_npub())
            .map(|s| s.name())
            .unwrap_or_else(|| "Unknown".to_string());
        let buyer_name = self
            .contact_service
            .get_contact(&invoice.buyer_npub())
            .map(|b| b.name())
            .unwrap_or_else(|| "Unknown".to_string());
        println!(
            "{}, Status:{:?}, Seller:{}, Buyer:{}, Date:{}, Due Date:{}, Total: {}",
            invoice.id(),
            invoice.status(),
            seller_name,
            buyer_name,
            invoice.date().date_naive(),
            invoice.due_date().date_naive(),
            invoice.total()
        )
    }

    pub fn post_ar(&self, invoice: &mut Invoice) {
        let is_ar_invoice = self
            .contact_service
            .get_identities()
            .iter()
            .map(|c| c.npub())
            .find(|npub| npub == &invoice.seller_npub())
            .is_some();
        assert!(is_ar_invoice);
        if is_ar_invoice {
            // verify buyer and items have required account information
            let buyer_asset_account = self
                .contact_service
                .get_account_ids(&invoice.buyer_npub())
                .asset_account_id()
                .and_then(|a_id| self.account_service.get_account(&a_id))
                .expect("buyer asset account not found");
            assert_eq!(buyer_asset_account.account_type(), &AccountType::Asset);
            let item_accounts = invoice
                .items()
                .iter()
                .map(|item| {
                    let catalog_item_id = item.catalog_item().id();
                    let catalog_item_account = self
                        .catalog_service
                        .get_item_account(&invoice.seller_npub(), &catalog_item_id)
                        .and_then(|a_id| self.account_service.get_account(&a_id))
                        .expect("catalog item account not found");
                    assert_eq!(catalog_item_account.account_type(), &AccountType::Revenue);
                    (item.clone(), catalog_item_account)
                })
                .collect::<Vec<(InvoiceItem, Account)>>();
            let mut total_amount = Decimal::ZERO;
            let mut invoice_entries = item_accounts
                .iter()
                .map(|(invoice_item, account)| {
                    let item_amount =
                        invoice_item.quantity() * invoice_item.catalog_item().unit_price();
                    total_amount += item_amount;
                    AccountEntry::new(
                        account.id(),
                        invoice.date(),
                        item_amount.neg(),
                        invoice_item.catalog_item().description().to_string(),
                        SourceModule::ArInvoice,
                    )
                })
                .collect::<Vec<AccountEntry>>();
            // TODO insert entry id to ar invoice mapping
            let offset_entry = AccountEntry::new(
                buyer_asset_account.id(),
                invoice.date(),
                total_amount,
                format!("AR invoice {}", invoice.id()),
                SourceModule::ArInvoice,
            );
            invoice_entries.push(offset_entry);
            self.account_service.insert_entries(&invoice_entries);
            invoice.set_status(Posted);
            self.db.insert_ar_invoice(&invoice);
        } else {
            // verify seller and items have required account information
            let seller_liability_account = self
                .contact_service
                .get_account_ids(&invoice.seller_npub())
                .liability_account_id()
                .and_then(|a_id| self.account_service.get_account(&a_id))
                .expect("seller liability account not found");
            assert_eq!(
                seller_liability_account.account_type(),
                &AccountType::Liability
            );
            let item_accounts = invoice
                .items()
                .iter()
                .map(|item| {
                    let catalog_item_id = item.catalog_item().id();
                    let catalog_item_account = self
                        .catalog_service
                        .get_item_account(&invoice.seller_npub(), &catalog_item_id)
                        .and_then(|a_id| self.account_service.get_account(&a_id))
                        .expect("catalog item account not found");
                    assert_eq!(catalog_item_account.account_type(), &AccountType::Expense);
                    (item.clone(), catalog_item_account)
                })
                .collect::<Vec<(InvoiceItem, Account)>>();
            let mut total_amount = Decimal::ZERO;
            let mut invoice_entries = item_accounts
                .iter()
                .map(|(invoice_item, account)| {
                    let item_amount =
                        invoice_item.quantity() * invoice_item.catalog_item().unit_price();
                    total_amount += item_amount;
                    AccountEntry::new(
                        account.id(),
                        invoice.date(),
                        item_amount,
                        invoice_item.catalog_item().description().to_string(),
                        SourceModule::ApInvoice,
                    )
                })
                .collect::<Vec<AccountEntry>>();
            // TODO insert entry id to ar invoice mapping
            let offset_entry = AccountEntry::new(
                seller_liability_account.id(),
                invoice.date(),
                total_amount.neg(),
                format!("AP invoice {}", invoice.id()),
                SourceModule::ApInvoice,
            );
            invoice_entries.push(offset_entry);
            self.account_service.insert_entries(&invoice_entries);
            self.db
                .insert_ar_invoice_account_entries(&invoice, &invoice_entries);
            invoice.set_status(Posted);
            self.db.insert_ap_invoice(&invoice);
        }
    }

    pub fn post_ap(&self, invoice: &mut Invoice) {
        let is_ap_invoice = self
            .contact_service
            .get_identities()
            .iter()
            .map(|c| c.npub())
            .find(|npub| npub == &invoice.buyer_npub())
            .is_some();
        assert!(is_ap_invoice);

        // verify seller and items have required account information
        let seller_liability_account = self
            .contact_service
            .get_account_ids(&invoice.seller_npub())
            .liability_account_id()
            .and_then(|a_id| self.account_service.get_account(&a_id))
            .expect("seller liability account not found");
        assert_eq!(
            seller_liability_account.account_type(),
            &AccountType::Liability
        );
        let item_accounts = invoice
            .items()
            .iter()
            .map(|item| {
                let catalog_item_id = item.catalog_item().id();
                let catalog_item_account = self
                    .catalog_service
                    .get_item_account(&invoice.seller_npub(), &catalog_item_id)
                    .and_then(|a_id| self.account_service.get_account(&a_id))
                    .expect("catalog item account not found");
                assert_eq!(catalog_item_account.account_type(), &AccountType::Expense);
                (item.clone(), catalog_item_account)
            })
            .collect::<Vec<(InvoiceItem, Account)>>();
        let mut total_amount = Decimal::ZERO;
        let mut invoice_entries = item_accounts
            .iter()
            .map(|(invoice_item, account)| {
                let item_amount =
                    invoice_item.quantity() * invoice_item.catalog_item().unit_price();
                total_amount += item_amount;
                AccountEntry::new(
                    account.id(),
                    invoice.date(),
                    item_amount,
                    invoice_item.catalog_item().description().to_string(),
                    SourceModule::ApInvoice,
                )
            })
            .collect::<Vec<AccountEntry>>();

        let offset_entry = AccountEntry::new(
            seller_liability_account.id(),
            invoice.date(),
            total_amount.neg(),
            format!("AP invoice {}", invoice.id()),
            SourceModule::ApInvoice,
        );
        invoice_entries.push(offset_entry);
        self.account_service.insert_entries(&invoice_entries);
        self.db
            .insert_ap_invoice_account_entries(&invoice, &invoice_entries);
        invoice.set_status(Posted);
        self.db.insert_ap_invoice(&invoice);
    }
}
