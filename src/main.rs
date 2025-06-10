// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]

use crate::bitcoin::{TxDetails, TxStatus, TxType};
use crate::cli::{CliOpts, CliSubCommand, ContactSubCommand, InvoiceSubCommand, WalletSubCommand};
use crate::config::{BankConfig, Config};
use crate::contact::db::ContactDb;
use crate::contact::{Contact, ContactName, encrypt_nsec};
use crate::cost_basis::get_day_open;
use crate::cost_basis::{
    BtcBuy, CostBasisDb, CostBasisMethod, ExchangeRate, calc_btc_sell_by_lots_average,
    calc_btc_sell_by_lots_in_order,
};
use crate::invoice::{DueDate, Invoice, InvoiceDb, InvoiceItem, PaymentMethod};
use bdk_bitcoind_rpc::Emitter;
use bdk_bitcoind_rpc::bitcoincore_rpc::bitcoin::key::rand;
use bdk_bitcoind_rpc::bitcoincore_rpc::{Auth, Client, RpcApi};
use bdk_wallet::KeychainKind::{External, Internal};
use bdk_wallet::bitcoin::{Address, Transaction};
use bdk_wallet::chain::{Anchor, ChainPosition, CheckPoint};
use bdk_wallet::rusqlite::Connection;
use bdk_wallet::{Balance, KeychainKind, PersistedWallet, Wallet};
use chrono::{DateTime, Local, TimeZone, Utc};
use clap::Parser;
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Confirm, FuzzySelect, Input, MultiSelect, Password, Select};
use log::info;
use nostr_sdk::Keys;
use nostr_sdk::prelude::encrypt;
use nostr_sdk::{PublicKey, ToBech32, Url, nostr};
use redb::Database;
use ring::hmac::Key;
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive, Zero};
use serde_json::json;
use std::collections::HashMap;
use std::fmt::{Display, Formatter, write};
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

mod bill_pay;
mod bitcoin;
mod cli;
mod config;
mod contact;
mod cost_basis;
mod invoice;

#[tokio::main]
async fn main() {
    env_logger::init();
    let cli_opts: CliOpts = CliOpts::parse();

    // specify the path to your TOML file
    let config_file = cli_opts.config_file;

    // load the config struct from the config file
    let config = Config::load(&config_file);
    let data_dir = &cli_opts.data_dir;

    // create the data directory if it doesn't exist
    fs::create_dir_all(&data_dir).expect("Failed to create data directory");

    // load or create wallets
    let mut wallets = load_or_create_wallets(&config, data_dir);

    // open redb file
    let db_file = Path::new(&format!(
        "{}/btcsync.redb",
        &data_dir.as_path().to_str().unwrap()
    ))
    .to_path_buf();
    // setup database file
    info!("database: {}", &db_file.display());
    let db = Database::create(db_file).expect("failed to create database");
    let contact_db = ContactDb::new(&db);
    let cost_basis_db = CostBasisDb::new(&db);
    let invoice_db: InvoiceDb = InvoiceDb::new(&db);

    // find my identities
    let ids = contact_db.get_identities();
    let id = if ids.is_empty() {
        let (keys, password, contact) = new_identity_input(&config);
        println!(
            "{}: {}",
            contact.name(),
            contact
                .npub()
                .to_bech32()
                .expect("failed to convert npub to bech32")
        );
        if Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt("Add new identity?")
            .interact()
            .unwrap()
        {
            contact_db.insert_identity(keys.secret_key(), &password, &contact);
            contact
        } else {
            panic!("Failed to add identity");
        }
    } else if ids.len() == 1 {
        ids[0].clone()
    } else {
        identity_input("identity", &contact_db)
    };

    let client = {
        let prompt = format!("password for: {}", id.name());
        let password = password_input(&prompt);
        let nsec = contact_db
            .get_identity_nsec(&id.npub(), &password)
            .expect("missing nsec for identity");
        let keys = Keys::new(nsec);
        let client = nostr_sdk::Client::new(keys);
        for relay in id.relays() {
            client.add_relay(relay).await.expect("failed to add relay");
        }
        client
    };
    client.connect().await;

    match cli_opts.subcommand {
        CliSubCommand::Contact(command) => match command {
            ContactSubCommand::Det => {
                todo!()
            }
            ContactSubCommand::New => {
                let contact = new_contact_input();
                contact_db.insert_contact(&contact);
            }
            ContactSubCommand::Sum => {
                println!("Contact Summary");
                for contact in contact_db.get_contacts() {
                    contact.summary()
                }
            }
            ContactSubCommand::Syn => {
                todo!()
            }
        },
        CliSubCommand::Invoice(command) => match command {
            InvoiceSubCommand::New => {
                let invoice =
                    invoice_input(&config, &contact_db, &invoice_db, &mut wallets, data_dir);
                invoice_db.insert_ar_invoice(&invoice)
            }
            InvoiceSubCommand::Sum => {
                println!("Invoice Summary");
                println!("== AP invoices ==");
                for invoice in invoice_db.get_ap_invoices() {
                    invoice.summary()
                }
                println!("\n== AR invoices ==");
                for invoice in invoice_db.get_ar_invoices() {
                    invoice.summary()
                }
            }
            InvoiceSubCommand::Det => {
                todo!()
            }
            InvoiceSubCommand::Snd => {
                let invoices = select_ar_invoices_input(&id, &invoice_db);
                // send invoices
                send_invoices(&client, &invoices).await;
            }
            InvoiceSubCommand::Syn => {
                // sync invoices with nostr
                sync_invoices(&client, &id, &contact_db, &invoice_db).await;
            }
        },
        CliSubCommand::Wallet(command) => match command {
            WalletSubCommand::Bal => {
                wallets.iter().for_each(|(name, wallet)| {
                    let day_open_price = get_day_open(
                        &cost_basis_db,
                        config.coindesk_apikey(),
                        config.fiat(name).currency,
                        Utc::now(),
                    );
                    let balance = wallet.balance().trusted_spendable().to_btc();
                    let fiat_balance = Decimal::from_f64(balance).unwrap() * day_open_price;
                    let currency = config.fiat(name).currency;
                    println!(
                        "{}: spendable balance is {} BTC @ {} {4:?}/BTC = {} {4:?}",
                        name,
                        balance,
                        day_open_price.round_dp(config.fiat(name).currency.scale()),
                        fiat_balance.round_dp(config.fiat(name).currency.scale()),
                        currency
                    );
                });
            }
            WalletSubCommand::Syn => {
                // sync all wallets with the blockchain
                sync_wallets(&config, data_dir, &mut wallets, &cost_basis_db);
            }
            WalletSubCommand::Txs => {
                wallets.iter().for_each(|(name, wallet)| {
                    println!("\n{}: {}", name, wallet.balance().trusted_spendable());
                    let mut wallet_txs = wallet.transactions().collect::<Vec<_>>();
                    wallet_txs.sort_by_key(|wallet_tx| wallet_tx.chain_position);
                    wallet_txs.iter().rev().for_each(|wallet_tx| {
                        let tx_details = TxDetails::new(&wallet, wallet_tx);
                        match tx_details.tx_type {
                            TxType::Received(amount) => {
                                println!(
                                    "{}: Txid {}: RECV {}",
                                    tx_details.tx_status,
                                    short_txid(&tx_details.tx),
                                    amount.display_dynamic()
                                );
                            }
                            TxType::Sent { amount, fee } => {
                                println!(
                                    "{}: Txid {}: SENT {}",
                                    tx_details.tx_status,
                                    short_txid(&tx_details.tx),
                                    amount.display_dynamic()
                                );
                                println!(
                                    "{}: Txid {}: FEE  {}",
                                    tx_details.tx_status,
                                    short_txid(&tx_details.tx),
                                    fee.display_dynamic()
                                );
                            }
                        }
                    });
                });
            }
        },
    }
}

fn string_input(prompt: &str) -> String {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .interact_text()
        .expect("invalid input string")
}

fn password_input(prompt: &str) -> String {
    // TODO validate strong password
    Password::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .interact()
        .expect("invalid input string")
}

fn string_select_input(prompt: &str, items: &Vec<String>) -> String {
    let selected = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(items)
        .interact()
        .expect("invalid input string");
    items[selected].clone()
}

fn u32_input(prompt: &str, default: u32, max: u32) -> u32 {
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

fn decimal_input(prompt: &str, default: Decimal, max: Option<Decimal>) -> Decimal {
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

fn datetime_input(prompt: &str) -> DateTime<Utc> {
    Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(Local::now())
        .interact_text()
        .expect("invalid date time")
        .to_utc()
}

fn due_date_input(prompt: &str) -> DueDate {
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

fn new_identity_input(config: &Config) -> (nostr_sdk::Keys, String, Contact) {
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
            let nsec = string_input("nsec");
            nostr_sdk::Keys::parse(&nsec).expect("invalid nsec")
        }
        _ => unreachable!(),
    };
    let name = string_input("Name");
    let mut contact = Contact::new(keys.public_key, name);
    let relays = &config.nostr().relays;
    contact.add_relays(relays.clone());
    let password = password_input("Password");
    (keys, password, contact)
}

fn new_contact_input() -> Contact {
    let npub = string_input("Npub");
    let npub = nostr_sdk::PublicKey::parse(&npub).expect("invalid npub");
    let name = string_input("Name");
    Contact::new(npub, name)
}

fn payment_methods_input<F>(
    prompt: &str,
    mut next_address_fn: F,
    bank_config: BankConfig,
) -> Vec<PaymentMethod>
where
    F: FnMut() -> Address,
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
        methods.push(PaymentMethod::Bitcoin { percent, address });
    }
    if all_selected.contains(&1) {
        let percent = decimal_input("Wire Percent", percent_remaining, Some(percent_max));
        methods.push(PaymentMethod::Wire {
            percent,
            bank_config,
        })
    }
    methods
}

fn invoice_item_input() -> InvoiceItem {
    let quantity = decimal_input("Quantity", Decimal::from_f32(1.0).unwrap(), None);
    let units = string_input("Units");
    let unit_price = decimal_input("Unit Price", Decimal::from_f32(1.0).unwrap(), None);
    let description = string_input("Description");
    InvoiceItem::new(quantity, units, unit_price, description)
}

fn invoice_input(
    config: &Config,
    contact_db: &ContactDb,
    invoice_db: &InvoiceDb,
    wallets: &mut HashMap<String, PersistedWallet<Connection>>,
    data_dir: &PathBuf,
) -> Invoice {
    let seller = identity_input("Seller", contact_db);
    let buyer = contact_input("Buyer", contact_db);
    let date = datetime_input("Date");
    let due_date = due_date_input("Due Date");

    let wallet_names = wallets.keys().map(|k| k.to_string()).collect();
    let wallet_name = string_select_input("Wallet Name", &wallet_names);
    let mut wallet = wallets.get_mut(&wallet_name).expect("invalid wallet name");
    let address_fn = || {
        let address = wallet.reveal_next_address(KeychainKind::External).address;
        let mut wallet_db = open_sqlite_connection(data_dir, &wallet_name);
        wallet
            .persist(&mut wallet_db)
            .expect("failed to persist wallet");
        address
    };
    let bank_names = config.banks().keys().map(|k| k.to_string()).collect();
    let bank_name = string_select_input("Bank Name", &bank_names);
    let bank_config = config.banks().get(&bank_name).expect("invalid bank name");
    let payment_methods = payment_methods_input("Payment Methods", address_fn, bank_config.clone());
    let number = invoice_db.next_ar_invoice_number(date);

    let mut items = Vec::new();
    while Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Add Item?")
        .interact()
        .unwrap()
    {
        items.insert(0, invoice_item_input());
    }

    let mut invoice = Invoice::new(
        number,
        seller.npub(),
        buyer.npub(),
        date,
        due_date,
        payment_methods,
        items,
    );

    if Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Add PO Number?")
        .interact()
        .unwrap()
    {
        let po = string_input("PO Number");
        invoice.set_po_number(po);
    };

    if Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Add Memo?")
        .interact()
        .unwrap()
    {
        let memo = string_input("Memo");
        invoice.set_memo(memo);
    };

    invoice
}

struct InvoiceNumber(Invoice);
impl Display for InvoiceNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.number())
    }
}

fn select_ar_invoices_input(id: &Contact, invoice_db: &InvoiceDb) -> Vec<Invoice> {
    let invoice_nums = invoice_db
        .get_ar_invoices()
        .into_iter()
        .filter(|inv| inv.seller() == id.npub())
        .map(|inv| InvoiceNumber(inv))
        .collect::<Vec<_>>();
    let selections = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("invoices")
        .items(&invoice_nums[..])
        .interact()
        .unwrap();
    invoice_nums
        .into_iter()
        .enumerate()
        .filter(|(index, inv_num)| selections.contains(&index))
        .map(|(index, inv_num)| inv_num.0)
        .collect()
}

fn identity_input(prompt: &str, contact_db: &ContactDb) -> Contact {
    let identities = contact_db.get_identities();
    let selections = identities
        .into_iter()
        .map(|c| ContactName(c))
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

fn contact_input(prompt: &str, contact_db: &ContactDb) -> Contact {
    let identities = contact_db.get_identities();
    let mut contacts = contact_db.get_contacts();
    contacts.retain(|c| !identities.contains(c));
    let selections = contacts
        .into_iter()
        .map(|c| ContactName(c))
        .collect::<Vec<_>>();
    let selection = FuzzySelect::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(&selections[..])
        .interact()
        .unwrap();

    println!("Contact selected: {:?}", selections[selection]);
    selections[selection].0.clone()
}

fn short_txid(tx: &Transaction) -> String {
    let txid = tx.compute_txid().to_string();
    format!("{}..{}", &txid[..6], &txid[txid.len() - 6..])
}

fn sync_wallets(
    config: &Config,
    data_dir: &PathBuf,
    wallets: &mut HashMap<String, PersistedWallet<Connection>>,
    cost_basis_db: &CostBasisDb,
) {
    // create RPC client
    let rpc_client: Client = if let Some(cookie_auth) = config.bitcoind_rpc().cookie_auth.clone() {
        Client::new(
            &config.bitcoind_rpc().url,
            Auth::CookieFile(cookie_auth.into()),
        )
        .expect("could not create rpc client with cookie auth")
    } else if let Some(basic_auth) = config.bitcoind_rpc().basic_auth.clone() {
        Client::new(
            &config.bitcoind_rpc().url,
            Auth::UserPass(basic_auth.0, basic_auth.1),
        )
        .expect("could not create rpc client with basic auth")
    } else {
        panic!("cookie or basic auth is required")
    };

    let blockchain_info = rpc_client
        .get_blockchain_info()
        .expect("could not get blockchain info");
    println!(
        "\nConnected to Bitcoin Core RPC.\nChain: {}\nLatest block: {} at height {}\n",
        blockchain_info.chain, blockchain_info.best_block_hash, blockchain_info.blocks,
    );

    wallets.iter_mut().for_each(|(name, mut wallet)| {
        print!("Syncing {}...", name);
        rpc_sync_wallet(&mut wallet, &rpc_client);
        let mut conn = open_sqlite_connection(data_dir, name);
        wallet.persist(&mut conn).unwrap();
        // create missing BtcBuy and BtcSell lots

        let mut wallet_txs = wallet.transactions().collect::<Vec<_>>();
        wallet_txs.sort_by_key(|wallet_tx| wallet_tx.chain_position);
        wallet_txs
            .iter()
            .map(|wallet_tx| TxDetails::new(&wallet, wallet_tx))
            .filter(|tx_details| match tx_details.tx_status {
                TxStatus::Confirmed { .. } => true,
                _ => false,
            })
            .for_each(|tx_details| {
                match tx_details.tx_type {
                    TxType::Received(amount) => {
                        // check if buy lot was created
                        if cost_basis_db
                            .get_btc_buy_with_ref(tx_details.tx.compute_txid().to_string())
                            .is_none()
                        {
                            // if not create and insert new lot
                            let date_time = tx_details.tx_status.date_time().unwrap();
                            let currency = config.fiat(name).currency;
                            // TODO use exchange rate source
                            let source = config.fiat(name).exchange_rate_source;
                            let coindesk_apikey = config.coindesk_apikey();
                            // get exchange rate for date_time and rate source
                            let rate =
                                get_day_open(&cost_basis_db, coindesk_apikey, currency, date_time);
                            let exchange_rate = ExchangeRate {
                                currency,
                                rate,
                                source,
                            };
                            let txid_ref = tx_details.tx.compute_txid().to_string();
                            let btc_buy = BtcBuy::new(date_time, amount, exchange_rate, txid_ref);
                            let (btc_buy_id, btc_buy) = cost_basis_db.new_btc_buy(btc_buy);
                            println!("added btc_buy: {}, {:?}", btc_buy_id, btc_buy);
                        }
                    }
                    TxType::Sent { amount, fee } => {
                        // check if sell lot was created
                        if cost_basis_db
                            .get_btc_sell_with_ref(tx_details.tx.compute_txid().to_string())
                            .is_none()
                        {
                            // if not create and insert new lot
                            let date_time = tx_details.tx_status.date_time().unwrap();
                            let currency = config.fiat(name).currency;
                            // TODO use exchange rate source
                            let source = config.fiat(name).exchange_rate_source;
                            let coindesk_apikey = config.coindesk_apikey();
                            // get exchange rate for date_time and rate source
                            let rate =
                                get_day_open(&cost_basis_db, coindesk_apikey, currency, date_time);
                            let exchange_rate = ExchangeRate {
                                currency,
                                rate,
                                source,
                            };
                            let txid_ref = tx_details.tx.compute_txid().to_string();
                            match config.fiat(name).cost_basis {
                                CostBasisMethod::FIFO => {
                                    let fifo_btc_buys =
                                        cost_basis_db.get_btc_buy_in_order_for_amount(amount, true);
                                    let (updated_btc_buys, btc_sell) =
                                        calc_btc_sell_by_lots_in_order(
                                            date_time,
                                            amount,
                                            exchange_rate,
                                            txid_ref,
                                            fifo_btc_buys,
                                        );
                                    let new_btc_sell = cost_basis_db.new_btc_sell(btc_sell);
                                    println!("added fifo btc_sell: {:?}", new_btc_sell);
                                    updated_btc_buys.into_iter().for_each(
                                        |(btc_buy_id, btc_buy)| {
                                            let updated_btc_buy = cost_basis_db
                                                .update_btc_buy(btc_buy_id, btc_buy.clone());
                                            println!(
                                                "updated btc_buy: {}, {:?}",
                                                btc_buy_id, btc_buy
                                            );
                                        },
                                    );
                                }
                                CostBasisMethod::LIFO => {
                                    let lifo_btc_buys = cost_basis_db
                                        .get_btc_buy_in_order_for_amount(amount, false);
                                    let (updated_btc_buys, btc_sell) =
                                        calc_btc_sell_by_lots_in_order(
                                            date_time,
                                            amount,
                                            exchange_rate,
                                            txid_ref,
                                            lifo_btc_buys,
                                        );
                                    let new_btc_sell = cost_basis_db.new_btc_sell(btc_sell);
                                    println!("added lifo btc_sell: {:?}", new_btc_sell);
                                    updated_btc_buys.into_iter().for_each(
                                        |(btc_buy_id, btc_buy)| {
                                            let updated_btc_buy = cost_basis_db
                                                .update_btc_buy(btc_buy_id, btc_buy.clone());
                                            println!(
                                                "updated btc_buy: {}, {:?}",
                                                btc_buy_id, btc_buy
                                            );
                                        },
                                    );
                                }
                                CostBasisMethod::AVERAGE => {
                                    let all_btc_buys = cost_basis_db.get_all_btc_buy();
                                    let btc_sell = calc_btc_sell_by_lots_average(
                                        date_time,
                                        amount,
                                        exchange_rate,
                                        txid_ref,
                                        all_btc_buys,
                                    );
                                    let (btc_sell_id, btc_sell) =
                                        cost_basis_db.new_btc_sell(btc_sell);
                                    println!(
                                        "added average btc_sell: {}, {:?}",
                                        btc_sell_id, btc_sell
                                    );
                                }
                            };
                        }
                    }
                }
            });
        println!("done");
    })
}

async fn send_invoices(client: &nostr_sdk::Client, invoices: &[Invoice]) {
    // TODO group invoices by buyer npub and send in single event
    for invoice in invoices {
        let tags = &[format!(
            "{}:{}",
            invoice
                .seller()
                .to_bech32()
                .expect("failed to convert to bech32"),
            invoice.number()
        )];
        let rumor_extra_tags = [nostr_sdk::Tag::custom(
            nostr_sdk::TagKind::Custom("invoices".into()),
            tags,
        )];
        let json_invoices = serde_json::to_string(&[invoice]).unwrap();
        client
            .send_private_msg(invoice.buyer(), json_invoices, rumor_extra_tags)
            .await
            .expect("unable to send private msg");
    }
}

async fn sync_invoices(
    client: &nostr_sdk::Client,
    id: &Contact,
    contact_db: &ContactDb<'_>,
    invoice_db: &InvoiceDb<'_>,
) {
    let gift_wrap_filter = nostr_sdk::Filter::new()
        .pubkey(id.npub())
        .kind(nostr_sdk::Kind::GiftWrap);
    let events = client
        .fetch_events(gift_wrap_filter, Duration::from_secs(60))
        .await
        .expect("unable to fetch events");

    for event in events {
        event.verify().expect("unable to verify event");
        match client.unwrap_gift_wrap(&event).await {
            Ok(nostr_sdk::prelude::UnwrappedGift { rumor, sender }) => {
                let invoices: Vec<Invoice> = serde_json::from_str(&rumor.content)
                     .expect("rumor can't be deserialized to invoices");
                 dbg!(&invoices);
                invoices.iter().for_each(|inv| {
                    assert_eq!(inv.seller(), sender);
                    invoice_db.insert_ap_invoice(&inv);
                })
            }
            Err(e) => {
                dbg!(e);
            }
        }
    }
}

fn open_sqlite_connection(data_dir: &PathBuf, name: &str) -> Connection {
    let wallet_file = PathBuf::from_str(&[name, ".sqlite"].concat()).unwrap();
    let wallet_file = data_dir.join(wallet_file);
    Connection::open(wallet_file).expect("Failed to open wallet database")
}

fn rpc_sync_wallet(wallet: &mut PersistedWallet<Connection>, rpc_client: &Client) {
    let wallet_tip: CheckPoint = wallet.latest_checkpoint();
    let mut emitter = Emitter::new(rpc_client, wallet_tip.clone(), wallet_tip.height());

    while let Some(block) = emitter.next_block().unwrap() {
        //print!("{} ", block.block_height());
        wallet
            .apply_block_connected_to(&block.block, block.block_height(), block.connected_to())
            .unwrap();
    }
    let mempool_emissions: Vec<(Transaction, u64)> = emitter.mempool().unwrap();
    wallet.apply_unconfirmed_txs(mempool_emissions);
}

fn load_or_create_wallets(
    config: &Config,
    data_dir: &PathBuf,
) -> HashMap<String, PersistedWallet<Connection>> {
    config
        .wallets()
        .iter()
        .map(|(name, wallet_config)| {
            let mut conn = open_sqlite_connection(&data_dir, &name);
            let descriptors = wallet_config.descriptors();
            let wallet_opt = Wallet::load()
                .descriptor(External, Some(descriptors[0].clone()))
                .descriptor(Internal, Some(descriptors[1].clone()))
                .check_network(config.network())
                .load_wallet(&mut conn)
                .expect("Failed to load wallet");
            let wallet = match wallet_opt {
                Some(wallet) => {
                    println!("Loaded {} database.", name);
                    wallet
                }
                None => {
                    println!("Creating {} database.", name);
                    Wallet::create(descriptors[0].clone(), descriptors[1].clone())
                        .network(config.network())
                        .create_wallet(&mut conn)
                        .expect("Failed to create wallet")
                }
            };
            //println!("opened wallet: {}", name);
            (name.clone(), wallet)
        })
        .collect()
}
