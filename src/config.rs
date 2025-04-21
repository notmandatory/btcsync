// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::fiat::{CostBasisMethod, CurrencyCode};
use bdk_wallet::bitcoin::Network;
use bdk_wallet::descriptor::ExtendedDescriptor;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Default bitcoin wallet config, fiat currency and cost basis method and labels.
#[derive(Debug, Deserialize, PartialEq, Eq, Clone)]
pub struct Config {
    /// Bitcoin network
    pub network: Network,
    /// Fiat currency for cost basis
    pub currency: CurrencyCode,
    /// Fiat cost basis method
    pub cost_basis: CostBasisMethod,

    #[cfg(feature = "rpc")]
    pub bitcoind_rpc: BitcoindRpcConfig,

    /// Default accounts payable label
    pub ap_label: String,
    /// Default accounts receivable label
    pub ar_label: String,
    /// Default realized gain/loss label
    pub realized_label: String,
    /// Default unrealized gain/loss label
    pub unrealized_label: String,
    /// Default bitcoin on-chain fee label
    pub onchain_fee_label: String,
    /// Default bitcoin broker exchange fee label
    pub exchange_fee_label: String,
    /// Coindesk price quote API key
    pub coindesk_apikey: String,
    /// The bitcoind RPC config

    /// Specific bitcoin wallet configs
    pub wallets: HashMap<String, WalletConfig>,
}

impl Config {
    pub fn load<P: AsRef<Path>>(config_file: P) -> Config {
        // Read the file contents
        let config_toml = fs::read_to_string(config_file).expect("Failed to read the config file");
        // Deserialize the TOML data into the Config struct
        toml::de::from_str(&config_toml).expect("Failed to parse config TOML")
    }
}

/// The bitcoind RPC client config.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct BitcoindRpcConfig {
    /// Sets the bitcoind RPC server url.
    pub url: String,
    /// Sets the optional bitcoind RPC basic authentication.
    pub basic_auth: Option<(String, String)>,
    /// Sets the optional bitcoind RPC cookie authentication.
    pub cookie_auth: Option<String>,
}

/// A specific bitcoin wallet config, fiat currency and cost basis method and labels.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct WalletConfig {
    /// Public key bitcoin wallet multi-path descriptor
    pub descriptor: ExtendedDescriptor,
    /// Bitcoin network
    pub network: Option<Network>,
    /// Fiat currency for cost basis
    pub currency: Option<CurrencyCode>,
    /// Fiat cost basis method
    pub cost_basis: Option<CostBasisMethod>,
    /// Default accounts payable label
    pub ap_label: Option<String>,
    /// Default accounts receivable label
    pub ar_label: Option<String>,
    /// Default realized gain/loss label
    pub realized_label: Option<String>,
    /// Default unrealized gain/loss label
    pub unrealized_label: Option<String>,
    /// Default bitcoin on-chain fee label
    pub onchain_fee_label: Option<String>,
    /// Default bitcoin broker exchange fee label
    pub exchange_fee_label: Option<String>,
}

impl WalletConfig {
    pub fn descriptors(&self) -> Vec<ExtendedDescriptor> {
        if self.descriptor.is_multipath() {
            self.descriptor.clone().into_single_descriptors().unwrap()
        } else {
            vec![self.descriptor.clone()]
        }
    }
}

// #[cfg(any(feature = "rpc"))]
// /// Parse the proxy (user:password) argument from the cli input.
// pub(crate) fn parse_rpc_auth(s: &str) -> Result<(String, String), String> {
//     let parts: Vec<_> = s.split(':').collect();
//     if parts.len() != 2 {
//         return Err(format!("Invalid authentication method: {}", s));
//     }
//     let user = parts[0].to_string();
//     let password = parts[1].to_string();
//     Ok((user, password))
// }
