// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::Account;
use crate::catalog::types::CatalogItem;
use crate::config::{BankConfig, Config};
use crate::contact::ContactService;
use crate::contact::types::{Contact, ContactName};
use crate::cost_basis::types::ExchangeRateSource::CoindeskDayOpen;
use crate::invoice::types::{DueDate, Invoice, InvoiceItem, PaymentMethod};
use crate::open_sqlite_connection;
use bdk_wallet::bitcoin::Address;
use bdk_wallet::rusqlite::Connection;
use bdk_wallet::{KeychainKind, PersistedWallet};
use chrono::{DateTime, Local, Utc};
use clap::{Parser, Subcommand};
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Confirm, Input, MultiSelect, Password, Select};
use nostr_sdk::PublicKey;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use std::collections::HashMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};

#[derive(PartialEq, Clone, Debug, Parser)]
#[command(version, about, long_about = None)]
pub struct CliOpts {
    /// Configuration file
    #[arg(
        env = "BTCSYNC_CONFIG",
        short = 'c',
        long = "config",
        default_value = "./test_data/btcsync.toml"
    )]
    pub config_file: PathBuf,
    /// Data directory
    #[arg(
        env = "BTCSYNC_DATA",
        short = 'd',
        long = "data",
        default_value = "./test_data"
    )]
    pub data_dir: PathBuf,

    /// Top level cli sub-commands.
    #[command(subcommand)]
    pub subcommand: CliSubCommand,
}

/// Top level cli sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum CliSubCommand {
    /// Account sub-commands
    #[command(subcommand)]
    Account(AccountSubCommand),
    /// Catalog sub-commands
    #[command(subcommand)]
    Catalog(CatalogSubCommand),
    /// Contact sub-commands
    #[command(subcommand)]
    Contact(ContactSubCommand),
    /// Invoice sub-commands
    #[command(subcommand)]
    Invoice(InvoiceSubCommand),
    /// Payment sub-commands
    #[command(subcommand)]
    Payment(PaymentSubCommand),
    /// Wallet sub-commands
    #[command(subcommand)]
    Wallet(WalletSubCommand),
}

/// Contact sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum AccountSubCommand {
    /// Get details for an account
    Details,
    /// Add a new account
    Add,
    /// Get summary list of accounts
    List,
}

/// Catalog sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum CatalogSubCommand {
    /// Add a new catalog item
    Add,
    /// Edit details for a catalog item
    Edit,
    /// Get summary list of catalog items
    List,
    /// Send catalog items to contacts
    Send,
}

/// Contact sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum ContactSubCommand {
    /// Add a new contact
    Add,
    /// Edit details for a contact
    Edit,
    /// Get summary list of contacts
    List,
    /// Sync contacts with nostr relays
    Sync,
}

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
}

/// Payment sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum PaymentSubCommand {
    /// Get details for a BTC batch payment
    Details,
    /// Create new BTC batch payment
    New,
    /// Export PSBT for BTC batch payment
    Export,
    /// Import PSBT for BTC batch payment
    Import,
    /// Send BTC batch payment to signer(s)
    Send,
    /// Get summary list of BTC batch payments
    List,
}

/// Wallet sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum WalletSubCommand {
    /// Get wallet balances
    Balance,
    /// Sync wallets with blockchain
    Sync,
    /// List wallet transactions
    List,
    /// Add or remove signer
    Signer,
}

pub fn string_input<S: Into<String>>(prompt: &str, default: S) -> String {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(default.into())
        .interact_text()
        .expect("invalid input string")
}

pub fn password_input(prompt: &str) -> String {
    // TODO validate strong password
    Password::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .interact()
        .expect("invalid input string")
}

pub fn string_select_input(prompt: &str, items: &[String]) -> String {
    let selected = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(items)
        .interact()
        .expect("invalid input string");
    items[selected].clone()
}

pub fn u32_input(prompt: &str, default: u32, max: u32) -> u32 {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(default)
        .validate_with({
            move |input: &u32| -> Result<(), &str> {
                if input <= &max {
                    Ok(())
                } else {
                    Err("Number must be less than or equal to max")
                }
            }
        })
        .interact_text()
        .expect("invalid u32 input number")
}

pub fn decimal_input(prompt: &str, default: Decimal, max: Option<Decimal>) -> Decimal {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(default)
        .validate_with({
            move |input: &Decimal| -> Result<(), &str> {
                if let Some(max) = max {
                    if input <= &max {
                        Ok(())
                    } else {
                        Err("Number must be less than or equal to max")
                    }
                } else {
                    Ok(())
                }
            }
        })
        .interact_text()
        .expect("invalid decimal input number")
}

pub fn datetime_input(prompt: &str) -> DateTime<Utc> {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(Local::now())
        .interact_text()
        .expect("invalid date time")
        .to_utc()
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

pub fn new_identity_input(config: &Config) -> (nostr_sdk::Keys, String, Contact) {
    let items = &["Create", "Import"];
    let item = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("Missing nostr identity")
        .items(items)
        .default(0)
        .interact()
        .expect("invalid input due date");
    let keys = match item {
        0 => nostr_sdk::Keys::generate(),
        1 => {
            let nsec = string_input("nsec", "");
            nostr_sdk::Keys::parse(&nsec).expect("invalid nsec")
        }
        _ => unreachable!(),
    };
    let display_name = string_input("display name", "");
    let mut contact = Contact::new(keys.public_key, Some(display_name));
    let relays = &config.nostr().relays;
    contact.add_relays(relays.clone());
    let password = password_input("Password");
    (keys, password, contact)
}

pub fn new_contact_input() -> Contact {
    let npub = string_input("Npub", "");
    let npub = PublicKey::parse(&npub).expect("invalid npub");
    let display_name = string_input("Display Name", "");
    Contact::new(npub, Some(display_name))
}

pub fn payment_methods_input<AF, BF>(
    prompt: &str,
    mut next_address_fn: AF,
    bank_config_fn: BF,
) -> Vec<PaymentMethod>
where
    AF: FnMut() -> Address,
    BF: Fn() -> BankConfig,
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
        let bank_config = bank_config_fn();
        methods.push(PaymentMethod::Wire {
            percent,
            bank_config,
        })
    }
    methods
}

pub fn catalog_item_input(catalog_items: &Vec<CatalogItem>) -> &CatalogItem {
    let items = catalog_items
        .iter()
        .map(|i| {
            format!(
                "{}: {} @ {} {}",
                i.number(),
                i.description(),
                i.unit_price(),
                i.units()
            )
        })
        .collect::<Vec<_>>();
    let item = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("select item")
        .items(items.as_slice())
        .default(0)
        .interact()
        .expect("invalid input due date");
    catalog_items.get(item).expect("invalid item")
}

pub fn invoice_item_input(catalog_item: &CatalogItem) -> InvoiceItem {
    let quantity = decimal_input("Quantity", Decimal::from_f32(1.0).unwrap(), None);
    InvoiceItem::new(quantity, catalog_item)
}

pub fn bank_input(config: &Config) -> BankConfig {
    let bank_names = config
        .banks()
        .keys()
        .map(|k| k.to_string())
        .collect::<Vec<String>>();
    let bank_name = string_select_input("Bank Name", &bank_names);
    config
        .banks()
        .get(&bank_name)
        .expect("invalid bank name")
        .clone()
}

pub fn wallet_address_input(
    wallets: &mut HashMap<String, PersistedWallet<Connection>>,
    data_dir: &Path,
) -> Address {
    let wallet_names = wallets
        .keys()
        .map(|k| k.to_string())
        .collect::<Vec<String>>();
    let wallet_name = string_select_input("Wallet Name", &wallet_names);
    let wallet = wallets.get_mut(&wallet_name).expect("invalid wallet name");
    let address = wallet.reveal_next_address(KeychainKind::External).address;
    let mut wallet_db = open_sqlite_connection(data_dir, &wallet_name);
    wallet
        .persist(&mut wallet_db)
        .expect("failed to persist wallet");
    address
}

pub fn ap_invoice_input<AF, BF>(
    identities: &Vec<Contact>,
    contacts: &Vec<Contact>,
    catalog_items: Vec<CatalogItem>,
    bank_config_fn: BF,
    new_address_fn: AF,
) -> Invoice
where
    BF: Fn() -> BankConfig,
    AF: FnMut() -> Address,
{
    let seller = contact_input("Seller", identities);
    let mut buyers = contacts.clone();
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

    let payment_methods = payment_methods_input("Payment Methods", new_address_fn, bank_config_fn);
    let mut invoice = Invoice::new(
        seller.npub(),
        buyer.npub(),
        date,
        due_date,
        payment_methods,
        items,
    );
    ap_invoice_po_input(&mut invoice);
    ap_invoice_memo_input(&mut invoice);
    invoice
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

struct InvoiceSummary((Invoice, String));
impl Display for InvoiceSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let date: DateTime<Utc> = self.0.0.id().datetime().into();
        let date = date.format("%Y-%m-%d").to_string();
        let date_part = &self.0.0.id().to_string()[..10];
        let id_part = &self.0.0.id().to_string()[10..];
        write!(
            f,
            "{} {}_{} to buyer: {} total: {}",
            date,
            date_part,
            id_part,
            self.0.1,
            self.0.0.total()
        )
    }
}

pub fn select_invoices_input(
    invoices: Vec<Invoice>,
    contact_service: &ContactService,
) -> Vec<Invoice> {
    let invoice_nums = invoices
        .into_iter()
        .map(|inv| {
            let buyer = contact_service
                .get_contact(&inv.buyer_npub())
                .expect("invalid buyer");
            InvoiceSummary((inv, buyer.name()))
        })
        .collect::<Vec<_>>();
    let selections = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("invoices")
        .items(&invoice_nums[..])
        .interact()
        .unwrap();
    invoice_nums
        .into_iter()
        .enumerate()
        .filter(|(index, _inv_num)| selections.contains(index))
        .map(|(_index, inv_num)| inv_num.0.0)
        .collect()
}

pub fn contact_input(prompt: &str, contacts: &Vec<Contact>) -> Contact {
    let selections = contacts
        .into_iter()
        .map(|c| ContactName(c.clone()))
        .collect::<Vec<_>>();
    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(0)
        .items(&selections[..])
        .interact()
        .unwrap();

    //println!("Identity selected: {:?}", selections[selection]);
    selections[selection].0.clone()
}

pub fn wallet_name_input(wallets: &HashMap<String, PersistedWallet<Connection>>) -> String {
    let wallet_names = wallets
        .keys()
        .map(|k| k.to_string())
        .collect::<Vec<String>>();
    string_select_input("Wallet Name", &wallet_names)
}

pub fn accounts_input(prompt: &str, accounts: Vec<Account>) -> Vec<Account> {
    let items = accounts
        .iter()
        .map(|a| format!("{}: '{}' {}", a.number(), a.description(), a.account_type()))
        .collect::<Vec<_>>();
    let defaults = &[];
    let all_selected = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(&items[..])
        .defaults(&defaults[..])
        .interact()
        .expect("invalid payment methods selected");
    all_selected
        .iter()
        .map(|p| accounts[*p].clone())
        .collect::<Vec<_>>()
}
