// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../../../README.md")]

use crate::bitcoin::TxStatus;
use crate::payment::BtcPaymentService;

use crate::account::AccountService;
use crate::account::cli::{AccountSubCommand, single_account_input};
use crate::account::types::{Account, AccountType, SourceModule};
use crate::catalog::CatalogService;
use crate::catalog::cli::{CatalogSubCommand, catalog_item_input};
use crate::catalog::types::CatalogItem;
use crate::cli::{
    CliOpts, CliSubCommand, WalletSubCommand, bank_input, decimal_input, password_input,
    string_input, u32_input, wallet_address_input, wallet_name_input,
};
use crate::config::Config;
use crate::contact::ContactService;
use crate::contact::cli::{
    ContactSubCommand, contact_input, new_contact_input, new_identity_input,
};
use crate::cost_basis::CostBasisService;
use crate::cost_basis::types::{BtcBuy, CostBasisMethod, ExchangeRate};
use crate::cost_basis::{calc_btc_sell_by_lots_average, calc_btc_sell_by_lots_in_order};
use crate::invoice::InvoiceService;
use crate::invoice::cli::{InvoiceSubCommand, ap_invoice_input, select_invoices_input};
use crate::invoice::types::PaymentMethod;
use crate::invoice::types::Status::{BtcConfirmed, BtcConfirming, New, Posted, Sent};
use crate::payment::cli::PaymentSubCommand;
use bdk_bitcoind_rpc::Emitter;
use bdk_bitcoind_rpc::bitcoincore_rpc::{Auth, Client, RpcApi};
use bdk_redb::Store;
use bdk_wallet::KeychainKind::{External, Internal};
use bdk_wallet::bitcoin::{Address, FeeRate, Transaction};
use bdk_wallet::chain::CheckPoint;
use bdk_wallet::{PersistedWallet, Wallet};
use chrono::Utc;
use clap::Parser;
use dialoguer::Confirm;
use dialoguer::theme::ColorfulTheme;
use log::info;
use nostr_sdk::ToBech32;
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

mod account;
mod bitcoin;
mod catalog;
mod cli;
mod config;
mod contact;
mod cost_basis;
mod invoice;
mod macros;
mod payment;

#[tokio::main]
async fn main() {
    env_logger::init();
    let cli_opts: CliOpts = CliOpts::parse();

    // specify the path to your TOML file
    let config_file = cli_opts.config_file;

    // TODO pre-validate only pubkeys are used in wallet and nostr configs?
    // load the config struct from the config file
    let config = Config::load(&config_file);

    let data_dir = &cli_opts.data_dir;

    // create the data directory if it doesn't exist
    fs::create_dir_all(data_dir).expect("Failed to create data directory");

    // open redb file
    let db_file = Path::new(&format!(
        "{}/btcsync.redb",
        &data_dir.as_path().to_str().unwrap()
    ))
    .to_path_buf();
    // setup database file
    info!("database: {}", &db_file.display());
    let db = Database::create(db_file).expect("failed to create database");
    let db = Arc::new(db);

    // load or create wallets
    let mut wallets = load_or_create_wallets(&config, db.clone());

    let account_service = AccountService::new(db.clone());
    let catalog_service = CatalogService::new(db.clone());
    let cost_basis_service = CostBasisService::new(db.clone());
    let contact_service = ContactService::new(db.clone());
    let invoice_service = InvoiceService::new(db.clone());
    let btc_payment_service = BtcPaymentService::new(db.clone());

    // load gl accounts if none exist
    if account_service.get_accounts().is_empty() {
        print!("Adding GL accounts...");
        for config_account in config.gl_accounts() {
            let account = Account::new(
                config_account.number,
                config_account.description,
                config_account.account_type,
            );
            print!(" {}", account.number());
            account_service.insert_account(&account);
        }
        println!(".");
    }

    // find my identities
    let ids = contact_service.get_identities();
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
            contact_service.insert_identity(keys.secret_key(), &password, &contact);
            contact
        } else {
            panic!("Failed to add identity");
        }
    } else if ids.len() == 1 {
        ids[0].clone()
    } else {
        let identities = contact_service.get_identities();
        contact_input("identity", &identities)
    };

    let catalog_items = catalog_service.get_items(&id.npub());
    if catalog_items.is_empty() {
        print!("Adding catalog items...");
        for config_item in config.catalog_items() {
            let item = CatalogItem::new(
                id.npub(),
                config_item.number,
                config_item.units,
                config_item.unit_price,
                config_item.description,
            );
            let account = account_service
                .get_account_by_number(&config_item.gl_account_number)
                .expect("failed to get account for catalog item");
            catalog_service.insert_item(&item);
            catalog_service.set_item_account(&item.seller_npub(), &item.id(), &account.id());
            print!(" {}({})", item.number(), account.number());
        }
        println!(".");
    }

    match cli_opts.subcommand {
        CliSubCommand::Account(command) => match command {
            AccountSubCommand::Details => {
                let mut entries = account_service.get_entries();
                entries.sort_by_key(|e| {
                    let account = account_service
                        .get_account(&e.account_id())
                        .expect("failed to get account");
                    account.number()
                });
                for entry in entries {
                    let account = account_service
                        .get_account(&entry.account_id())
                        .expect("missing account");
                    let invoice_info = match entry.source() {
                        SourceModule::ArInvoice => invoice_service
                            .get_ar_invoice_for_account_entry(&entry.id())
                            .map(|inv| format!("{}, {:?}", inv.id(), inv.status())),
                        SourceModule::ApInvoice => invoice_service
                            .get_ap_invoice_for_account_entry(&entry.id())
                            .map(|inv| format!("{}, {:?}", inv.id(), inv.status())),
                        SourceModule::Payment => None,
                    }
                    .unwrap_or_default();
                    println!(
                        "{}\t{}\t{:8.2}\t'{}', {:?} {}",
                        account.number(),
                        //account.description(),
                        entry.date().format("%Y-%m-%d"),
                        entry.amount(),
                        entry.description(),
                        entry.source(),
                        invoice_info,
                    );
                }
            }
            AccountSubCommand::Add => {
                todo!()
            }
            AccountSubCommand::List => {
                let accounts = account_service.get_accounts();
                for account in accounts {
                    println!(
                        "{}: {} ({})",
                        account.number(),
                        account.description(),
                        account.account_type()
                    );
                }
            }
        },
        CliSubCommand::Catalog(command) => match command {
            CatalogSubCommand::Add => {
                todo!()
            }
            CatalogSubCommand::Edit => {
                let contacts = contact_service.get_contacts();
                let contact = contact_input("edit catalog for", &contacts);
                let catalog_items = catalog_service.get_items(&contact.npub());
                if !catalog_items.is_empty() {
                    let mut item = catalog_item_input(&catalog_items).clone();
                    // Item number, human readable
                    let new_number = string_input("number", item.number());
                    item.set_number(new_number);
                    // Units
                    let new_units = string_input("units", item.units());
                    item.set_units(new_units);
                    // Unit price
                    let new_unit_price = decimal_input("unit_price", item.unit_price(), None);
                    item.set_unit_price(new_unit_price);
                    // Description
                    let new_description = string_input("description", item.description());
                    item.set_description(new_description);
                    catalog_service.insert_item(&item);

                    // GL Accounts
                    let is_seller = contact_service
                        .get_identities()
                        .iter()
                        .map(|c| c.npub())
                        .find(|npub| npub == &contact.npub())
                        .is_some();
                    let account_type = if is_seller {
                        AccountType::Revenue
                    } else {
                        AccountType::Expense
                    };
                    let accounts = account_service
                        .get_accounts()
                        .into_iter()
                        .filter(|a| a.account_type() == &account_type)
                        .collect();

                    let existing_account =
                        catalog_service.get_item_account(&contact.npub(), &item.id());
                    let selected_accounts =
                        single_account_input("valid accounts", &accounts, existing_account);
                    let account_id = selected_accounts.map(|a| a.id());
                    if let Some(account_id) = account_id {
                        catalog_service.set_item_account(&contact.npub(), &item.id(), &account_id);
                    }
                } else {
                    println!("no catalog items to edit")
                }
            }
            CatalogSubCommand::List => {
                let contacts = contact_service.get_contacts();
                let contact = contact_input("seller", &contacts);
                let items = catalog_service.get_items(&contact.npub());
                for item in items {
                    let account = catalog_service
                        .get_item_account(&item.seller_npub(), &item.id())
                        .and_then(|a_id| account_service.get_account(&a_id));
                    println!(
                        "{}:{} '{}', {} {}, {}",
                        item.id(),
                        item.number(),
                        item.description(),
                        item.unit_price(),
                        item.units(),
                        account
                            .map(|a| {
                                let number = a.number().to_string();
                                let desc = a.description().to_string();
                                let acc_type = a.account_type().to_string();
                                format!("ACCT {} '{}' ({})", number, desc, acc_type)
                            })
                            .unwrap_or("No Account".to_string()),
                    );
                }
            }
            CatalogSubCommand::Send => {
                todo!()
            }
        },
        CliSubCommand::Contact(command) => match command {
            ContactSubCommand::Add => {
                let contact = new_contact_input();
                contact_service.insert_contact(&contact);
            }
            ContactSubCommand::Edit => {
                let id_npubs = contact_service
                    .get_identities()
                    .into_iter()
                    .map(|id| id.npub())
                    .collect::<Vec<_>>();
                let contacts = contact_service.get_contacts();
                let mut contact = contact_input("edit contact", &contacts);
                // Display name
                let new_display_name =
                    string_input("display name", contact.display_name().unwrap_or_default());
                contact.set_display_name(new_display_name);
                contact_service.insert_contact(&contact);
                // GL Accounts
                // don't set accounts for my id since needed accounts are found in contacts
                // and in bank and wallet configs
                if !id_npubs.contains(&contact.npub()) {
                    let all_accounts = account_service.get_accounts();
                    let asset_accounts: Vec<Account> = all_accounts
                        .iter()
                        .filter(|a| a.account_type() == &AccountType::Asset)
                        .cloned()
                        .collect();
                    let liability_accounts: Vec<Account> = all_accounts
                        .iter()
                        .filter(|a| a.account_type() == &AccountType::Liability)
                        .cloned()
                        .collect();
                    let mut existing_accounts = contact_service.get_account_ids(&contact.npub());

                    let selected_asset_account = single_account_input(
                        "asset account",
                        &asset_accounts,
                        existing_accounts.asset_account_id(),
                    );
                    let asset_account_id = selected_asset_account.map(|a| a.id());
                    existing_accounts.set_asset_account_id(asset_account_id);
                    let selected_liability_account = single_account_input(
                        "liability account",
                        &liability_accounts,
                        existing_accounts.liability_account_id(),
                    );
                    let liability_account_id = selected_liability_account.map(|a| a.id());
                    existing_accounts.set_liability_account_id(liability_account_id);

                    contact_service.set_account_ids(&contact.npub(), existing_accounts);
                }
            }
            ContactSubCommand::List => {
                println!("Contact Summary");
                for contact in contact_service.get_contacts() {
                    let account_ids = contact_service.get_account_ids(&contact.npub());
                    let asset_account = account_ids
                        .asset_account_id()
                        .and_then(|aid| account_service.get_account(&aid))
                        .map(|a| format!("asset account: {}", a.number()))
                        .unwrap_or("no asset account".to_string());
                    let liability_account = account_ids
                        .liability_account_id()
                        .and_then(|aid| account_service.get_account(&aid))
                        .map(|a| format!("liability account: {}", a.number()))
                        .unwrap_or("no liability account".to_string());
                    let accounts: String = format!(" {}, {}", asset_account, liability_account);
                    println!(
                        "Name: {}, npub: {}, {}",
                        contact.name(),
                        contact
                            .npub()
                            .to_bech32()
                            .expect("cant convert npub to bech32"),
                        accounts
                    )
                }
            }
            ContactSubCommand::Sync => {
                todo!()
            }
        },
        CliSubCommand::Invoice(command) => match command {
            InvoiceSubCommand::New => {
                let identities = contact_service.get_identities();
                let contacts = contact_service.get_contacts();
                let catalog_items = catalog_service.get_items(&id.npub());
                let bank_config_fn = || bank_input(&config);
                let new_address_fn = || wallet_address_input(&mut wallets, db.clone());
                let invoice = ap_invoice_input(
                    &identities,
                    &contacts,
                    catalog_items,
                    bank_config_fn,
                    new_address_fn,
                );
                invoice_service.insert_ar_invoice(&invoice)
            }
            InvoiceSubCommand::Post => {
                println!("AR Invoices");
                let ar_invoices = invoice_service
                    .get_ar_invoices()
                    .into_iter()
                    .filter(|invoice| invoice.status() == New)
                    .collect::<Vec<_>>();
                if !ar_invoices.is_empty() {
                    let selected_ar_invoices = select_invoices_input(ar_invoices, &contact_service);
                    for mut ar_invoice in selected_ar_invoices {
                        invoice_service.post_ar(&mut ar_invoice);
                    }
                } else {
                    println!("No un-posted AR invoices found");
                }
                println!("AP Invoices");
                let ap_invoices = invoice_service
                    .get_ap_invoices()
                    .into_iter()
                    .filter(|invoice| invoice.status() == Sent)
                    .collect::<Vec<_>>();
                if !ap_invoices.is_empty() {
                    let selected_ap_invoices = select_invoices_input(ap_invoices, &contact_service);
                    for mut ap_invoice in selected_ap_invoices {
                        invoice_service.post_ap(&mut ap_invoice);
                    }
                } else {
                    println!("No un-posted ap invoices found");
                }
            }
            InvoiceSubCommand::List => {
                println!("Invoice Summary");
                println!("== AP invoices ==");
                for invoice in invoice_service.get_ap_invoices() {
                    invoice_service.summary(&invoice)
                }
                println!("\n== AR invoices ==");
                for invoice in invoice_service.get_ar_invoices() {
                    invoice_service.summary(&invoice)
                }
            }
            InvoiceSubCommand::Details => {
                todo!()
            }
            InvoiceSubCommand::Send => {
                let ar_invoices = invoice_service
                    .get_ar_invoices()
                    .into_iter()
                    .filter(|invoice| invoice.status() == Posted)
                    .collect::<Vec<_>>();
                if !ar_invoices.is_empty() {
                    let invoices = select_invoices_input(ar_invoices, &contact_service);
                    // send AR invoices
                    let prompt = format!("password for: {}", id.name());
                    let password = password_input(&prompt);
                    invoice_service
                        .send_ar_invoices(&id, invoices, password)
                        .await;
                } else {
                    println!("No posted but not sent AR invoices found");
                }
            }
            InvoiceSubCommand::Sync => {
                let prompt = format!("password for: {}", id.name());
                let password = password_input(&prompt);

                // sync invoices with nostr
                invoice_service.sync_invoices(&id, password).await;
            }
        },
        CliSubCommand::Payment(command) => match command {
            PaymentSubCommand::Details => {
                todo!()
            }
            PaymentSubCommand::New => {
                let ap_invoices = invoice_service
                    .get_ap_invoices()
                    .into_iter()
                    .filter(|inv| inv.status() == Posted)
                    .filter(|inv| {
                        inv.payment_methods()
                            .iter()
                            .filter(|pm| match pm {
                                PaymentMethod::Bitcoin { .. } => true,
                                PaymentMethod::Wire { .. } => false,
                            })
                            .next()
                            .is_some()
                    })
                    .filter(|inv| {
                        btc_payment_service
                            .get_payment_for_invoice(inv.seller_npub(), inv.id())
                            .is_none()
                    })
                    .collect::<Vec<_>>();

                if !ap_invoices.is_empty() {
                    let invoices = select_invoices_input(ap_invoices, &contact_service);
                    let wallet_name = wallet_name_input(&wallets);
                    let wallet = wallets.get_mut(&wallet_name).unwrap();
                    let fee_rate = u32_input("fee rate", 1, 200);
                    let fee_rate = FeeRate::from_sat_per_vb(fee_rate as u64)
                        .expect("error converting fee to sat per vb");
                    btc_payment_service.new_batch(&config, wallet, wallet_name, fee_rate, invoices);
                } else {
                    println!("No unpaid ap invoices found");
                }
            }
            PaymentSubCommand::Export => {
                todo!()
            }
            PaymentSubCommand::Import => {
                todo!()
            }
            PaymentSubCommand::Send => {
                todo!()
            }
            PaymentSubCommand::List => btc_payment_service.get_payments().iter().for_each(|pay| {
                println!(
                    "{} status:{:?}, date: {}, fee: {}",
                    pay.id(),
                    pay.status(),
                    pay.date(),
                    pay.tx_fee().expect("missing psbt")
                );
            }),
        },
        CliSubCommand::Wallet(command) => match command {
            WalletSubCommand::Balance => {
                wallets.iter().for_each(|(name, wallet)| {
                    let day_open_price = &cost_basis_service.get_day_open(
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
            WalletSubCommand::Sync => {
                // sync all wallets with the blockchain
                sync_wallets(
                    &config,
                    db.clone(),
                    &mut wallets,
                    &cost_basis_service,
                    &invoice_service,
                );
            }
            WalletSubCommand::List => {
                wallets.iter().for_each(|(name, wallet)| {
                    let chain_tip = wallet.latest_checkpoint().height();
                    println!("\n{}: {}", name, wallet.balance().trusted_spendable());
                    let mut wallet_txs = wallet.transactions().collect::<Vec<_>>();
                    wallet_txs.sort_by_key(|wallet_tx| wallet_tx.chain_position);
                    wallet_txs.iter().rev().for_each(|wallet_tx| {
                        let tx_details = wallet
                            .tx_details(wallet_tx.tx_node.compute_txid())
                            .expect("unable to compute tx_details");
                        wallet_tx.tx_node.output.iter().for_each(|output| {
                            let script_buf = output.clone().script_pubkey;
                            let address = Address::from_script(&script_buf, config.network())
                                .expect("failed to get script address");
                            match wallet.derivation_of_spk(script_buf) {
                                None => {
                                    // sent to address
                                    println!(
                                        "{}: Txid {}: SENT {} to {}",
                                        TxStatus::from((chain_tip, &tx_details.chain_position)),
                                        short_txid(&tx_details.tx),
                                        output.value.display_dynamic(),
                                        address
                                    );
                                }
                                Some((External, index)) => {
                                    // received to address
                                    println!(
                                        "{}: Txid {}: RECV {} to {}:{}",
                                        TxStatus::from((chain_tip, &tx_details.chain_position)),
                                        short_txid(&tx_details.tx),
                                        output.value.display_dynamic(),
                                        index,
                                        address
                                    );
                                }
                                Some((Internal, _index)) => {
                                    // change address
                                }
                            }
                        });
                        // TODO is there a better way to find determine if I paid a fee amount?
                        if !tx_details.balance_delta.is_positive() {
                            if let Some(fee) = &tx_details.fee {
                                println!(
                                    "{}: Txid {}: FEE  {}",
                                    TxStatus::from((chain_tip, &tx_details.chain_position)),
                                    short_txid(&tx_details.tx),
                                    fee.display_dynamic()
                                );
                            }
                        }
                    });
                });
            }
            WalletSubCommand::Signer => {}
        },
    }
}

fn short_txid(tx: &Transaction) -> String {
    let txid = tx.compute_txid().to_string();
    format!("{}..{}", &txid[..6], &txid[txid.len() - 6..])
}

fn sync_wallets(
    config: &Config,
    db: Arc<Database>,
    wallets: &mut HashMap<String, PersistedWallet<Store>>,
    cost_basis_service: &CostBasisService,
    invoice_service: &InvoiceService,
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

    wallets.iter_mut().for_each(|(name, wallet)| {
        print!("Syncing {}...", name);
        let mut store = Store::new(db.clone(), name.clone()).expect("unable to open wallet db");
        rpc_sync_wallet(wallet, &rpc_client);
        wallet.persist(&mut store).unwrap();
        // create missing BtcBuy and BtcSell lots
        let chain_tip = wallet.latest_checkpoint().height();
        let mut wallet_txs = wallet
            .transactions()
            .filter(|tx_detail| tx_detail.chain_position.is_confirmed())
            .collect::<Vec<_>>();
        wallet_txs.sort_by_key(|wallet_tx| wallet_tx.chain_position);
        wallet_txs
            .iter()
            .map(|wallet_tx| {
                wallet
                    .tx_details(wallet_tx.tx_node.compute_txid())
                    .expect("unable to compute tx_details")
            })
            .for_each(|tx_details| {
                if tx_details.balance_delta.is_positive() {
                    // check if buy lot was created
                    if cost_basis_service
                        .get_btc_buy_with_ref(tx_details.tx.compute_txid().to_string())
                        .is_none()
                    {
                        // if not create and insert new lot
                        let date_time = TxStatus::from((chain_tip, &tx_details.chain_position))
                            .date_time()
                            .unwrap();
                        let currency = config.fiat(name).currency;
                        // TODO use exchange rate source
                        let source = config.fiat(name).exchange_rate_source.clone();
                        let coindesk_apikey = config.coindesk_apikey();
                        // get exchange rate for date_time and rate source
                        let rate =
                            cost_basis_service.get_day_open(coindesk_apikey, currency, date_time);
                        let exchange_rate = ExchangeRate {
                            currency,
                            rate,
                            source,
                        };
                        let txid_ref = tx_details.tx.compute_txid().to_string();
                        let btc_buy =
                            BtcBuy::new(date_time, tx_details.received, exchange_rate, txid_ref);
                        let (btc_buy_id, btc_buy) = cost_basis_service.new_btc_buy(btc_buy);
                        println!("added btc_buy: {}, {:?}", btc_buy_id, btc_buy);
                    }
                    // update corresponding ar invoice payments
                    tx_details.tx.output.iter().for_each(|output| {
                        let address = Address::from_script(&output.script_pubkey, config.network())
                            .expect("failed to get script address");
                        let tx_status = TxStatus::from((chain_tip, &tx_details.chain_position));
                        if let Some(mut invoice) =
                            invoice_service.get_ar_invoice_by_address(&address)
                        {
                            if tx_status.is_confirming() && invoice.status() != BtcConfirming {
                                invoice.set_status(BtcConfirming);
                                invoice_service.insert_ar_invoice(&invoice);
                            } else if tx_status.is_confirmed() && invoice.status() != BtcConfirmed {
                                invoice.set_status(BtcConfirmed);
                                invoice_service.insert_ar_invoice(&invoice);
                            }
                        }
                    })
                } else {
                    // check if sell lot was created
                    if cost_basis_service
                        .get_btc_sell_with_ref(tx_details.tx.compute_txid().to_string())
                        .is_none()
                    {
                        // if not create and insert new lot
                        let date_time = TxStatus::from((chain_tip, &tx_details.chain_position))
                            .date_time()
                            .unwrap();
                        let currency = config.fiat(name).currency;
                        // TODO use exchange rate source
                        let source = config.fiat(name).exchange_rate_source.clone();
                        let coindesk_apikey = config.coindesk_apikey();
                        // get exchange rate for date_time and rate source
                        let rate =
                            cost_basis_service.get_day_open(coindesk_apikey, currency, date_time);
                        let exchange_rate = ExchangeRate {
                            currency,
                            rate,
                            source,
                        };
                        let txid_ref = tx_details.tx.compute_txid().to_string();
                        match config.fiat(name).cost_basis {
                            CostBasisMethod::Fifo => {
                                let fifo_btc_buys = cost_basis_service
                                    .get_btc_buy_in_order_for_amount(tx_details.sent, true);
                                let (updated_btc_buys, btc_sell) = calc_btc_sell_by_lots_in_order(
                                    date_time,
                                    tx_details.sent,
                                    exchange_rate,
                                    txid_ref,
                                    fifo_btc_buys,
                                );
                                let new_btc_sell = cost_basis_service.new_btc_sell(btc_sell);
                                println!("added fifo btc_sell: {:?}", new_btc_sell);
                                updated_btc_buys
                                    .into_iter()
                                    .for_each(|(btc_buy_id, btc_buy)| {
                                        let _updated_btc_buy = cost_basis_service
                                            .update_btc_buy(btc_buy_id, btc_buy.clone());
                                        println!("updated btc_buy: {}, {:?}", btc_buy_id, btc_buy);
                                    });
                            }
                            CostBasisMethod::Lifo => {
                                let lifo_btc_buys = cost_basis_service
                                    .get_btc_buy_in_order_for_amount(tx_details.sent, false);
                                let (updated_btc_buys, btc_sell) = calc_btc_sell_by_lots_in_order(
                                    date_time,
                                    tx_details.sent,
                                    exchange_rate,
                                    txid_ref,
                                    lifo_btc_buys,
                                );
                                let new_btc_sell = cost_basis_service.new_btc_sell(btc_sell);
                                println!("added lifo btc_sell: {:?}", new_btc_sell);
                                updated_btc_buys
                                    .into_iter()
                                    .for_each(|(btc_buy_id, btc_buy)| {
                                        let _updated_btc_buy = cost_basis_service
                                            .update_btc_buy(btc_buy_id, btc_buy.clone());
                                        println!("updated btc_buy: {}, {:?}", btc_buy_id, btc_buy);
                                    });
                            }
                            CostBasisMethod::Average => {
                                let all_btc_buys = cost_basis_service.get_all_btc_buy();
                                let btc_sell = calc_btc_sell_by_lots_average(
                                    date_time,
                                    tx_details.sent,
                                    exchange_rate,
                                    txid_ref,
                                    all_btc_buys,
                                );
                                let (btc_sell_id, btc_sell) =
                                    cost_basis_service.new_btc_sell(btc_sell);
                                println!("added average btc_sell: {}, {:?}", btc_sell_id, btc_sell);
                            }
                        };
                    }
                    // check if there's a corresponding btc payment batch
                    // update corresponding ap invoice payments
                }
            });
        println!("done");
    })
}

fn rpc_sync_wallet(wallet: &mut PersistedWallet<Store>, rpc_client: &Client) {
    let wallet_tip: CheckPoint = wallet.latest_checkpoint();
    let mut emitter = Emitter::new(
        rpc_client,
        wallet_tip.clone(),
        wallet_tip.height(),
        wallet
            .transactions()
            .filter(|tx| tx.chain_position.is_unconfirmed()),
    );

    while let Some(block) = emitter.next_block().unwrap() {
        //print!("{} ", block.block_height());
        wallet
            .apply_block_connected_to(&block.block, block.block_height(), block.connected_to())
            .unwrap();
    }
    let mempool_event = emitter.mempool().unwrap();
    wallet.apply_evicted_txs(mempool_event.evicted_ats());
    wallet.apply_unconfirmed_txs(mempool_event.new_txs);
}

fn load_or_create_wallets(
    config: &Config,
    db: Arc<Database>,
) -> HashMap<String, PersistedWallet<Store>> {
    config
        .wallets()
        .iter()
        .map(|(name, wallet_config)| {
            let mut store = Store::new(db.clone(), name.clone()).expect("unable to open wallet db");
            let descriptors = wallet_config.descriptors();
            let wallet_opt = Wallet::load()
                .descriptor(External, Some(descriptors[0].clone()))
                .descriptor(Internal, Some(descriptors[1].clone()))
                .check_network(config.network())
                .load_wallet(&mut store)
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
                        .create_wallet(&mut store)
                        .expect("Failed to create wallet")
                }
            };
            //println!("opened wallet: {}", name);
            (name.clone(), wallet)
        })
        .collect()
}
