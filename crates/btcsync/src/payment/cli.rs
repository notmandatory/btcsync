// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use clap::Subcommand;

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
