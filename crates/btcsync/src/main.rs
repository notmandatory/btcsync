// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../../../README.md")]

use crate::bill_pay::BtcPaymentService;
use crate::bitcoin::TxStatus;

use crate::cli::{
    BillPaySubCommand, CliOpts, CliSubCommand, ContactSubCommand, InvoiceSubCommand,
    WalletSubCommand, ap_invoice_input, bank_input, identity_input, new_contact_input,
    new_identity_input, password_input, select_invoices_input, u32_input, wallet_address_input,
    wallet_name_input,
};
use crate::config::Config;
use crate::contact::ContactService;
use crate::cost_basis::CostBasisService;
use crate::cost_basis::{
    BtcBuy, CostBasisMethod, ExchangeRate, calc_btc_sell_by_lots_average,
    calc_btc_sell_by_lots_in_order,
};
use crate::invoice::InvoiceService;
use crate::invoice::Status::{BtcConfirmed, BtcConfirming};
use bdk_bitcoind_rpc::Emitter;
use bdk_bitcoind_rpc::bitcoincore_rpc::{Auth, Client, RpcApi};
use bdk_wallet::KeychainKind::{External, Internal};
use bdk_wallet::bitcoin::{Address, Amount, FeeRate, Transaction};
use bdk_wallet::chain::CheckPoint;
use bdk_wallet::rusqlite::Connection;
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
use std::path::{Path, PathBuf};
use std::str::FromStr;

mod bill_pay;
mod bitcoin;
mod cli;
mod config;
mod contact;
mod cost_basis;
mod invoice;
mod macros;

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
    fs::create_dir_all(data_dir).expect("Failed to create data directory");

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
    let cost_basis_service = CostBasisService::new(&db);
    let contact_service = ContactService::new(&db);
    let invoice_service = InvoiceService::new(&db);
    let btc_payment_service = BtcPaymentService::new(&db);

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
        identity_input("identity", identities)
    };

    match cli_opts.subcommand {
        CliSubCommand::Contact(command) => match command {
            ContactSubCommand::Details => {
                todo!()
            }
            ContactSubCommand::Add => {
                let contact = new_contact_input();
                contact_service.insert_contact(&contact);
            }
            ContactSubCommand::List => {
                println!("Contact Summary");
                for contact in contact_service.get_contacts() {
                    contact.summary()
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
                let bank_config_fn = || bank_input(&config);
                let new_address_fn = || wallet_address_input(&mut wallets, data_dir);
                let invoice = ap_invoice_input(
                    identities,
                    contacts,
                    bank_config_fn,
                    new_address_fn,
                );
                invoice_service.insert_ar_invoice(&invoice)
            }
            InvoiceSubCommand::List => {
                println!("Invoice Summary");
                println!("== AP invoices ==");
                for invoice in invoice_service.get_ap_invoices() {
                    invoice_service.summary(&contact_service, &invoice)
                }
                println!("\n== AR invoices ==");
                for invoice in invoice_service.get_ar_invoices() {
                    invoice_service.summary(&contact_service, &invoice)
                }
            }
            InvoiceSubCommand::Details => {
                todo!()
            }
            InvoiceSubCommand::Send => {
                let ar_invoices = invoice_service.get_ar_invoices();
                if !ar_invoices.is_empty() {
                    let invoices = select_invoices_input(ar_invoices);
                    // send AR invoices
                    let prompt = format!("password for: {}", id.name());
                    let password = password_input(&prompt);
                    invoice_service
                        .send_ar_invoices(&id, invoices, password)
                        .await;
                } else {
                    println!("No ar invoices found");
                }
            }
            InvoiceSubCommand::Sync => {
                let prompt = format!("password for: {}", id.name());
                let password = password_input(&prompt);

                // sync invoices with nostr
                invoice_service.sync_invoices(&id, password).await;
            }
        },
        CliSubCommand::BillPay(command) => match command {
            BillPaySubCommand::Details => {
                todo!()
            }
            BillPaySubCommand::New => {
                let ap_invoices = invoice_service.get_ap_invoices();
                let filtered_ap_invoices = ap_invoices
                    .into_iter()
                    .filter(|inv| {
                        btc_payment_service
                            .get_payment_for_invoice(&(inv.seller(), inv.id().to_string()))
                            .is_none()
                    })
                    .collect::<Vec<_>>();
                if !filtered_ap_invoices.is_empty() {
                    let invoices = select_invoices_input(filtered_ap_invoices);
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
            BillPaySubCommand::Export => {
                todo!()
            }
            BillPaySubCommand::Import => {
                todo!()
            }
            BillPaySubCommand::Send => {
                todo!()
            }
            BillPaySubCommand::List => btc_payment_service.get_payments().iter().for_each(|pay| {
                println!(
                    "{} status:{:?}, date: {}, fee: {}",
                    pay.number(),
                    pay.status(),
                    pay.date(),
                    pay.tx_fee()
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
                    data_dir,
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
                        if tx_details.balance_delta.is_positive() {
                            println!(
                                "{}: Txid {}: RECV {}",
                                TxStatus::from((chain_tip, &tx_details.chain_position)),
                                short_txid(&tx_details.tx),
                                &tx_details.balance_delta.display_dynamic()
                            );
                        } else {
                            println!(
                                "{}: Txid {}: SENT {}",
                                TxStatus::from((chain_tip, &tx_details.chain_position)),
                                short_txid(&tx_details.tx),
                                &tx_details
                                    .balance_delta
                                    .unsigned_abs()
                                    .unchecked_sub(tx_details.fee.unwrap_or(Amount::ZERO))
                                    .display_dynamic()
                            );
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
    data_dir: &Path,
    wallets: &mut HashMap<String, PersistedWallet<Connection>>,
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
        rpc_sync_wallet(wallet, &rpc_client);
        let mut conn = open_sqlite_connection(data_dir, name);
        wallet.persist(&mut conn).unwrap();
        // create missing BtcBuy and BtcSell lots
        let chain_tip = wallet.latest_checkpoint().height();
        let mut wallet_txs = wallet.transactions().collect::<Vec<_>>();
        wallet_txs.sort_by_key(|wallet_tx| wallet_tx.chain_position);
        wallet_txs
            .iter()
            .map(|wallet_tx| {
                wallet
                    .tx_details(wallet_tx.tx_node.compute_txid())
                    .expect("unable to compute tx_details")
            })
            .filter(|tx_detail| {
                matches!(
                    TxStatus::from((chain_tip, &tx_detail.chain_position)),
                    TxStatus::Confirmed { .. }
                )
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

// async fn send_ar_invoices(invoice_service: &InvoiceService<'_>, client: &nostr_sdk::Client, id:
// &Contact, mut invoices: Vec<Invoice>) {     // group invoices by buyer npubs and send in single
// event per buyer     // also set status to sent, but don't persist until after sending
//     let mut grouped_invoices = invoices
//         .into_iter()
//         .fold(HashMap::new(), |mut acc, mut invoice| {
//             invoice.set_status(Sent);
//             acc.entry(invoice.buyer().clone())
//                 .or_insert_with(Vec::new)
//                 .push(invoice);
//             acc
//         });
//     // send groups of invoices from seller to buyer
//     for (buyer, mut invoices) in grouped_invoices {
//         let invoice_tags: Vec<String> = invoices
//             .iter()
//             .map(|invoice| {
//                 assert_eq!(invoice.seller(), id.npub());
//                 format!(
//                     "{}:{}",
//                     id.npub().to_bech32().expect("failed to convert to bech32"),
//                     invoice.number()
//                 )
//             })
//             .collect::<Vec<_>>();
//         let rumor_extra_tags = [
//             nostr_sdk::Tag::custom(
//                 nostr_sdk::TagKind::Custom("seller".into()),
//                 [id.npub().to_bech32().expect("failed to convert to bech32")],
//             ),
//             nostr_sdk::Tag::custom(nostr_sdk::TagKind::Custom("invoices".into()), invoice_tags),
//         ];
//         let json_seller_invoices = serde_json::to_string(&(id, &invoices)).unwrap();
//         client
//             .send_private_msg(buyer, json_seller_invoices, rumor_extra_tags)
//             .await
//             .expect("unable to send private msg");
//         invoices.iter().for_each(|invoice| invoice_service.insert_ar_invoice(invoice));
//     }
// }

// async fn sync_invoices(
//     client: &nostr_sdk::Client,
//     id: &Contact,
//     contact_service: &ContactService<'_>,
//     invoice_service: &InvoiceService<'_>,
// ) {
//     let gift_wrap_filter = nostr_sdk::Filter::new()
//         .pubkey(id.npub())
//         .kind(nostr_sdk::Kind::GiftWrap);
//     let events: Events = client
//         .fetch_events(gift_wrap_filter, Duration::from_secs(60))
//         .await
//         .expect("unable to fetch events");
//
//     for event in events {
//         event.verify().expect("unable to verify event");
//         match client.unwrap_gift_wrap(&event).await {
//             Ok(nostr_sdk::prelude::UnwrappedGift { rumor, sender }) => {
//                 //dbg!(&rumor.content);
//                 let (seller, mut invoices): (Contact, Vec<Invoice>) =
//                     serde_json::from_str(&rumor.content)
//                         .expect("rumor can't be deserialized to invoices");
//                 //dbg!(&seller);
//                 assert_eq!(&seller.npub(), &sender);
//                 contact_service.insert_event(&event);
//                 contact_service.insert_contact(&seller);
//                 //dbg!(&invoices);
//                 invoices.iter_mut().for_each(|inv| {
//                     assert_eq!(inv.seller(), sender);
//                     inv.add_event(event.id, Sent);
//                     //dbg!(&inv);
//                     if *&inv.status() == Sent {
//                         invoice_service.insert_ap_invoice(&inv)
//                     }
//                 })
//             }
//             Err(e) => {
//                 dbg!(e);
//             }
//         }
//     }
// }

fn open_sqlite_connection(data_dir: &Path, name: &str) -> Connection {
    let wallet_file = PathBuf::from_str(&[name, ".sqlite"].concat()).unwrap();
    let wallet_file = data_dir.join(wallet_file);
    Connection::open(wallet_file).expect("Failed to open wallet database")
}

fn rpc_sync_wallet(wallet: &mut PersistedWallet<Connection>, rpc_client: &Client) {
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
    data_dir: &Path,
) -> HashMap<String, PersistedWallet<Connection>> {
    config
        .wallets()
        .iter()
        .map(|(name, wallet_config)| {
            let mut conn = open_sqlite_connection(data_dir, name);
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
