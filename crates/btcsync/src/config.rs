// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::{AccountNumber, AccountType};
use crate::cost_basis::types::CostBasisMethod;
use crate::cost_basis::types::{CurrencyCode, ExchangeRateSource};
use bdk_wallet::bitcoin::Network;
use bdk_wallet::descriptor::ExtendedDescriptor;
use nostr_sdk::PublicKey;
use rust_decimal::Decimal;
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

    /// GL accounts config
    gl_accounts: Vec<AccountConfig>,

    /// Catalog items config
    catalog_items: Vec<CatalogItemConfig>,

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

    pub fn gl_accounts(&self) -> Vec<AccountConfig> {
        self.gl_accounts.clone()
    }

    pub fn catalog_items(&self) -> Vec<CatalogItemConfig> {
        self.catalog_items.clone()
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

/// GL account config.
///
/// Used to create or update accounts from config file.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct AccountConfig {
    /// Account number
    pub number: u32,
    /// Account description
    pub description: String,
    /// Account type
    pub account_type: AccountType,
}

/// Catalog item config.
///
/// Used to create or update catalog items from config file.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct CatalogItemConfig {
    /// Item number, human readable
    pub number: String,
    /// Units
    pub units: String,
    /// Unit price
    pub unit_price: Decimal,
    /// Description
    pub description: String,
    /// GL Account Number
    /// For AR invoice items, use revenue accounts
    pub gl_account_number: AccountNumber,
}

/// Bitcoin wallet config, fiat currency and cost basis method and labels.
#[derive(Debug, Deserialize, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct WalletConfig {
    /// Public key bitcoin wallet multi-path descriptor
    pub descriptor: ExtendedDescriptor,
    pub fiat_config: Option<FiatConfig>,
    pub required_signers: Vec<PublicKey>,
    pub optional_signers: Vec<PublicKey>,
    /// Asset GL account number
    pub gl_account_number: u32,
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
    /// Asset GL account number
    pub gl_account_number: u32,
}
