// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::cli::AccountSubCommand;
use crate::catalog::cli::CatalogSubCommand;
use crate::config::{BankConfig, Config};
use crate::contact::cli::ContactSubCommand;
use crate::invoice::cli::InvoiceSubCommand;
use crate::open_sqlite_connection;
use crate::payment::cli::PaymentSubCommand;
use bdk_wallet::bitcoin::Address;
use bdk_wallet::rusqlite::Connection;
use bdk_wallet::{KeychainKind, PersistedWallet};
use chrono::{DateTime, Local, Utc};
use clap::{Parser, Subcommand};
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Input, Password, Select};
use rust_decimal::Decimal;
use std::collections::HashMap;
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

pub fn wallet_name_input(wallets: &HashMap<String, PersistedWallet<Connection>>) -> String {
    let wallet_names = wallets
        .keys()
        .map(|k| k.to_string())
        .collect::<Vec<String>>();
    string_select_input("Wallet Name", &wallet_names)
}
