// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::catalog::cli::catalog_item_input;
use crate::catalog::types::CatalogItem;
use crate::cli::{
    bank_input, datetime_input, decimal_input, string_input, string_select_input, u32_input,
};
use crate::config::BankConfig;
use crate::contact::ContactService;
use crate::contact::cli::contact_input;
use crate::contact::types::{Contact, ContactPurpose};
use crate::cost_basis::types::ExchangeRateSource::CoindeskDayOpen;
use crate::invoice::Invoice;
use crate::invoice::types::{DeliveryMethod, DueDate, InvoiceItem, PaymentMethod};
use bdk_wallet::bitcoin::Address;
use chrono::{DateTime, Utc};
use clap::Subcommand;
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Confirm, MultiSelect, Select};
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use std::collections::HashMap;
use std::str::FromStr;

/// Invoice sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum InvoiceSubCommand {
    /// Get details for an invoice
    #[clap(alias = "d")]
    Details,
    /// Create new AR invoice(s)
    New,
    /// Send AR invoice(s) to buyer via nostr
    Send,
    /// Get summary list of invoices
    List,
    /// Sync invoices with nostr relays
    Sync,
    /// Post invoices to gl accounts
    Post,
}

pub fn ap_invoice_input<AF>(
    identities: &[Contact],
    contacts: &[Contact],
    catalog_items: Vec<CatalogItem>,
    banks: &HashMap<String, BankConfig>,
    new_address_fn: AF,
) -> Invoice
where
    AF: FnMut() -> Address,
{
    let seller = contact_input("Seller", identities);
    let mut buyers = contacts.to_vec();
    buyers.retain(|c| !identities.contains(c));
    let buyer = contact_input("Buyer", &buyers);
    let date = datetime_input("Date");
    let due_date = due_date_input("Due Date");

    let mut items = Vec::new();
    loop {
        let catalog_item = catalog_item_input(&catalog_items);
        items.insert(0, invoice_item_input(catalog_item));
        if !Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt("Add new item?")
            .interact()
            .unwrap()
        {
            break;
        }
    }

    let payment_methods = payment_methods_input("Payment Methods", banks, new_address_fn);

    let delivery_method = delivery_method_input(&buyer);
    let mut invoice = Invoice::new(
        seller.npub(),
        buyer.npub(),
        date,
        due_date,
        payment_methods,
        delivery_method,
        items,
    );
    ap_invoice_po_input(&mut invoice);
    ap_invoice_memo_input(&mut invoice);
    invoice
}

pub fn delivery_method_input(buyer: &Contact) -> DeliveryMethod {
    let method_names = ["Address", "Bank", "Bitcoin", "Internet", "Other"];
    let method = string_select_input("Delivery method", &method_names);
    match method {
        "Address" => {
            let (contact_purpose, address) = address_input("", buyer.addresses());
            DeliveryMethod::Address(contact_purpose, address)
        }
        "Bank" => {
            // DeliveryMethod::Bank()
            todo!()
        }
        "Bitcoin" => {
            let bitcoin_address = string_input("Bitcoin address", "");
            // TODO check address network
            let address = Address::from_str(&bitcoin_address)
                .expect("invalid bitcoin address")
                .assume_checked();
            DeliveryMethod::Bitcoin(address)
        }
        "Internet" => DeliveryMethod::Internet,
        "Other" => {
            let method = string_input("Delivery method", "");
            DeliveryMethod::Other(method)
        }
        _ => panic!("Invalid method: {method}"),
    }
}

pub fn address_input(
    prompt: &str,
    addresses: &Vec<(ContactPurpose, String)>,
) -> (ContactPurpose, String) {
    let items = addresses
        .iter()
        .map(|(cp, a)| format!("{:?}: {}", cp, a))
        .collect::<Vec<String>>();
    let item = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(&items)
        .default(0)
        .interact()
        .expect("invalid input due date");
    addresses[item].clone()
}

pub fn ap_invoice_po_input(invoice: &mut Invoice) {
    if Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Add PO Number?")
        .interact()
        .unwrap()
    {
        let po = string_input("PO Number", "");
        invoice.set_po_number(po);
    }
}

pub fn ap_invoice_memo_input(invoice: &mut Invoice) {
    if Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Add Memo?")
        .interact()
        .unwrap()
    {
        let memo = string_input("Memo", "");
        invoice.set_memo(memo);
    }
}

pub fn select_invoices_input(
    invoices: Vec<Invoice>,
    contact_service: &ContactService,
) -> Vec<Invoice> {
    let invoice_summaries = invoices
        .iter()
        .map(|inv| {
            let seller = contact_service
                .get_contact(&inv.seller_npub())
                .expect("invalid seller");
            let buyer = contact_service
                .get_contact(&inv.buyer_npub())
                .expect("invalid buyer");
            let date: &DateTime<Utc> = &inv.id().datetime().into();
            let date = date.format("%Y-%m-%d").to_string();
            let date_part = &inv.id().to_string()[..10];
            let id_part = &inv.id().to_string()[10..];
            format!(
                "{} {}_{} seller: {}, buyer: {}, total: {}",
                date,
                date_part,
                id_part,
                seller.name(),
                buyer.name(),
                inv.total()
            )
        })
        .collect::<Vec<_>>();
    let selections = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("invoices")
        .items(&invoice_summaries[..])
        .interact()
        .unwrap();
    invoices
        .into_iter()
        .enumerate()
        .filter(|(index, _)| selections.contains(index))
        .map(|(_, inv)| inv)
        .collect()
}

pub fn invoice_item_input(catalog_item: &CatalogItem) -> InvoiceItem {
    let quantity = decimal_input("Quantity", Decimal::from_f32(1.0).unwrap(), None);
    InvoiceItem::new(quantity, catalog_item)
}

pub fn payment_methods_input<AF>(
    prompt: &str,
    banks: &HashMap<String, BankConfig>,
    mut next_address_fn: AF,
) -> Vec<PaymentMethod>
where
    AF: FnMut() -> Address,
{
    let items = &["bitcoin", "bank wire"];
    let defaults = &[true, false];
    let all_selected = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(&items[..])
        .defaults(&defaults[..])
        .interact()
        .expect("invalid payment methods selected");
    let mut methods = Vec::new();
    let mut percent_remaining = Decimal::from_f32(100.0).unwrap();
    let percent_max = Decimal::from_f32(100.0).unwrap();

    if all_selected.contains(&0) {
        let percent = decimal_input("Bitcoin Percent", percent_remaining, Some(percent_max));
        percent_remaining -= percent;
        let address = next_address_fn();
        methods.push(PaymentMethod::Bitcoin {
            percent,
            address,
            source: CoindeskDayOpen,
        });
    }
    if all_selected.contains(&1) {
        let percent = decimal_input("Wire Percent", percent_remaining, Some(percent_max));
        let bank_config = bank_input(banks);
        methods.push(PaymentMethod::Wire {
            percent,
            bank_config,
        })
    }
    methods
}

pub fn due_date_input(prompt: &str) -> DueDate {
    let items = &["On Receipt", "Exact Day", "Net Days"];
    let item = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(items)
        .default(0)
        .interact()
        .expect("invalid input due date");
    match item {
        0 => DueDate::OnReceipt,
        1 => {
            let date_time = datetime_input("Due Date");
            DueDate::Exact(date_time)
        }
        2 => {
            let days = u32_input("Days", 30, 365);
            DueDate::NetDays(days)
        }
        _ => unreachable!(),
    }
}
