// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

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
    /// Contact sub-commands
    #[command(subcommand)]
    Contact(ContactSubCommand),
    /// Invoice sub-commands
    #[command(subcommand)]
    Invoice(InvoiceSubCommand),
    /// Wallet sub-commands
    #[command(subcommand)]
    Wallet(WalletSubCommand),
}

/// Contact sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum ContactSubCommand {
    /// Get details for a contact
    Det,
    /// Add a new contact
    New,
    /// Get summary list of contacts
    Sum,
    /// Sync contacts with nostr relays
    Syn,
}

/// Invoice sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum InvoiceSubCommand {
    /// Get details for an invoice
    Det,
    /// Export AR invoice(s) to base64 encoded cbor data
    Exp,
    /// Import AP invoice(s) from base64 encoded cbor data
    Imp,
    /// Create new AR invoice(s)
    New,
    /// Create PSBT for AP invoice(s) payable in Bitcoin
    Pay,
    /// Get summary list of invoices
    Sum,
    /// Sync invoices with nostr relays
    Syn,
}

/// Wallet sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum WalletSubCommand {
    /// Get wallet balances
    Bal,
    /// Sync wallets with blockchain
    Syn,
    /// Get wallet transactions
    Txs,
}
