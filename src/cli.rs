// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use clap::{Parser, Subcommand};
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
    /// Get wallet balances
    Bal,
    /// Get wallet transactions
    Txs,
}
