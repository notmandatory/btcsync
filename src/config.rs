// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::cost_basis::{CostBasisMethod, CurrencyCode, ExchangeRateSource};
use bdk_wallet::bitcoin::Network;
use bdk_wallet::descriptor::ExtendedDescriptor;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Default bitcoin wallet config, fiat currency and cost basis method and labels.
#[derive(Debug, Deserialize, PartialEq, Eq, Clone)]
pub struct Config {
    /// Bitcoin network
    network: Network,

    /// Coindesk price quote API key
    coindesk_apikey: String,

    /// Nostr
    nostr: NostrConfig,

    /// The bitcoind RPC config
    #[cfg(feature = "rpc")]
    bitcoind_rpc: BitcoindRpcConfig,

    /// Default fiat config
    default_fiat: Option<FiatConfig>,

    /// Default account config
    default_accounts: Option<AccountConfig>,

    /// Specific bitcoin wallet configs
    wallets: HashMap<String, WalletConfig>,

    /// Bank wire configs
    banks: HashMap<String, BankConfig>,
}

impl Config {
    pub fn load<P: AsRef<Path>>(config_file: P) -> Config {
        // Read the file contents
        let config_toml = fs::read_to_string(config_file).expect("Failed to read the config file");
        // Deserialize the TOML data into the Config struct
        toml::de::from_str(&config_toml).expect("Failed to parse config TOML")
    }

    pub fn network(&self) -> Network {
        self.network
    }

    pub fn coindesk_apikey(&self) -> &str {
        &self.coindesk_apikey
    }

    pub fn nostr(&self) -> &NostrConfig {
        &self.nostr
    }

    #[cfg(feature = "rpc")]
    pub fn bitcoind_rpc(&self) -> &BitcoindRpcConfig {
        &self.bitcoind_rpc
    }

    pub fn fiat(&self, wallet_name: &str) -> &FiatConfig {
        let default_fiat = self.default_fiat.as_ref();
        if let Some(wallet_config) = self.wallets.get(wallet_name) {
            if let Some(fiat_config) = &wallet_config.fiat_config {
                fiat_config
            } else {
                default_fiat.expect("No wallet or default fiat config")
            }
        } else {
            default_fiat.expect("No wallet or default fiat config")
        }
    }

    pub fn account(&self, wallet_name: &str) -> &AccountConfig {
        let default_accounts = self.default_accounts.as_ref();
        if let Some(wallet_config) = self.wallets.get(wallet_name) {
            if let Some(accounts_config) = &wallet_config.account_config {
                accounts_config
            } else {
                default_accounts.expect("No wallet or default accounts config")
            }
        } else {
            default_accounts.expect("No wallet or default accounts config")
        }
    }

    pub fn wallets(&self) -> &HashMap<String, WalletConfig> {
        &self.wallets
    }

    pub fn banks(&self) -> &HashMap<String, BankConfig> {
        &self.banks
    }
}

/// The nostr client config.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct NostrConfig {
    /// Profile name.
    pub name: Option<String>,
    /// Profile display name.
    pub display_name: Option<String>,
    /// NIP-05 name.
    pub nip05: Option<String>,
    /// Relays.
    pub relays: Vec<String>,
}

#[cfg(feature = "rpc")]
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

/// Fiat currency, exchange rate and cost basis method config.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct FiatConfig {
    /// Fiat currency for cost basis
    pub currency: CurrencyCode,
    /// Fiat exchange rate source for cost basis
    pub exchange_rate_source: ExchangeRateSource,
    /// Fiat cost basis method
    pub cost_basis: CostBasisMethod,
}

/// Account labels config.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct AccountConfig {
    /// Bitcoin asset account label
    pub bitcoin_label: String,
    /// Accounts payable label
    pub ap_label: String,
    /// Accounts receivable label
    pub ar_label: String,
    /// Realized gain/loss label
    pub realized_label: String,
    /// Unrealized gain/loss label
    pub unrealized_label: String,
    /// Bitcoin on-chain fee label
    pub onchain_fee_label: String,
    /// Bitcoin broker exchange fee label
    pub exchange_fee_label: String,
}

/// Bitcoin wallet config, fiat currency and cost basis method and labels.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct WalletConfig {
    /// Public key bitcoin wallet multi-path descriptor
    pub descriptor: ExtendedDescriptor,
    pub fiat_config: Option<FiatConfig>,
    pub account_config: Option<AccountConfig>,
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

/// Bitcoin wallet config, fiat currency and cost basis method and labels.
#[derive(Debug, Serialize, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct BankConfig {
    pub name: String,
    pub address: String,
    pub routing_number: String,
    pub swift_bic_code: Option<String>,
    pub account_holder_name: String,
    pub account_number: String,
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
