// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]

use crate::cli::{CliOpts, CliSubCommand};
use crate::coindesk::get_day_open;
use crate::config::Config;
use crate::db::Db;
use bdk_bitcoind_rpc::Emitter;
use bdk_bitcoind_rpc::bitcoincore_rpc::{Auth, Client, RpcApi};
use bdk_wallet::KeychainKind::{External, Internal};
use bdk_wallet::bitcoin::{Amount, Transaction};
use bdk_wallet::chain::{Anchor, ChainPosition, CheckPoint, ConfirmationBlockTime};
use bdk_wallet::rusqlite::Connection;
use bdk_wallet::{Balance, PersistedWallet, Wallet};
use chrono::{DateTime, TimeZone, Utc};
use clap::Parser;
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use std::cmp::min;
use std::collections::HashMap;
use std::fs;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::str::FromStr;

mod bitcoin;
mod cli;
mod coindesk;
mod config;
mod db;
mod fiat;

fn main() {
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

    // sync all wallets at startup
    sync_wallets(&config, data_dir, &mut wallets);

    // open redb file
    let db_file = Path::new("test_data/btcsync.redb").to_path_buf();
    let db = Db::new(db_file);

    let day_open_price = get_day_open(
        &db,
        config.coindesk_apikey.clone(),
        config.currency,
        Utc::now(),
    );

    match cli_opts.subcommand {
        CliSubCommand::Bal => {
            wallets.iter().for_each(|(name, wallet)| {
                let balance = wallet.balance().trusted_spendable().to_btc();
                let fiat_balance = Decimal::from_f64(balance).unwrap() * day_open_price;
                let currency = config.currency;
                println!(
                    "{}: spendable balance is {} BTC @ {} {4:?}/BTC = {} {4:?}",
                    name,
                    balance,
                    day_open_price.round_dp(config.currency.scale()),
                    fiat_balance.round_dp(config.currency.scale()),
                    currency
                );
            });
        }
        CliSubCommand::Txs => {
            let currency = config.currency;
            wallets.iter().for_each(|(name, wallet)| {
                println!("\n{}: {}", name, wallet.balance().trusted_spendable());
                let wallet_tip = wallet.latest_checkpoint().height();
                let mut wallet_txs = wallet.transactions().collect::<Vec<_>>();
                wallet_txs.sort_by_key(|wallet_tx| wallet_tx.chain_position);
                wallet_txs.iter().rev().for_each(|wallet_tx| {
                    let tx = &wallet_tx.tx_node.tx;
                    let tx_id = tx.compute_txid();
                    let (sent, received) = wallet.sent_and_received(tx);

                    let chain_position = match wallet_tx.chain_position {
                        ChainPosition::Confirmed { anchor, .. } => {
                            let date_time = Utc.timestamp_opt(anchor.confirmation_time.to_i64().unwrap(), 0).unwrap();
                            let confirmations = wallet_tip - anchor.confirmation_height_upper_bound() + 1;
                            if confirmations < 6 {
                                format!("CONFIRMING({}): {}", confirmations, date_time)
                            } else {
                                format!("CONFIRMED: {}", date_time)
                            }
                        },
                        ChainPosition::Unconfirmed { .. } => {
                            "UNCONFIRMED".to_string()
                        },
                    };

                    if sent > received {
                        // sent payment
                        let fee = wallet.calculate_fee(tx).unwrap();
                        let amount = sent - received - fee;
                        println!("{}: SENT {}; fee {}", chain_position, amount, fee);
                    } else {
                        // received payment
                        let amount = received - sent;
                        println!("{}: RECV {}", chain_position, amount);
                    }
                });
            });
        }
    }
}

fn sync_wallets(
    config: &Config,
    data_dir: &PathBuf,
    wallets: &mut HashMap<String, PersistedWallet<Connection>>,
) {
    // create RPC client
    let rpc_client: Client = if let Some(cookie_auth) = config.bitcoind_rpc.cookie_auth.clone() {
        Client::new(
            &config.bitcoind_rpc.url,
            Auth::CookieFile(cookie_auth.into()),
        )
        .expect("could not create rpc client with cookie auth")
    } else if let Some(basic_auth) = config.bitcoind_rpc.basic_auth.clone() {
        Client::new(
            &config.bitcoind_rpc.url,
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
        let wallet_config = &config.wallets.get(name).unwrap();

        print!("Syncing {}...", name);
        rpc_sync_wallet(&mut wallet, &rpc_client);
        let mut conn = open_sqlite_connection(data_dir, name);
        wallet.persist(&mut conn).unwrap();
        let balance: Balance = wallet.balance();
        println!("done");
    })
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
        .wallets
        .iter()
        .map(|(name, wallet_config)| {
            let mut conn = open_sqlite_connection(&data_dir, &name);
            let descriptors = wallet_config.descriptors();
            let wallet_opt = Wallet::load()
                .descriptor(External, Some(descriptors[0].clone()))
                .descriptor(Internal, Some(descriptors[1].clone()))
                .check_network(wallet_config.network.unwrap_or(config.network))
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
                        .network(wallet_config.network.unwrap_or(config.network))
                        .create_wallet(&mut conn)
                        .expect("Failed to create wallet")
                }
            };
            //println!("opened wallet: {}", name);
            (name.clone(), wallet)
        })
        .collect()
}
