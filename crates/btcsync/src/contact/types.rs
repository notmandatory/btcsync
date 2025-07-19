// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::AccountId;
use nostr_sdk::{PublicKey, ToBech32};
use redb_derive::RedbSerdeValue;
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct Contact {
    /// Nostr public key.
    npub: PublicKey,
    /// Display name.
    display_name: Option<String>,
    /// NIP-05 name.
    nostr_nip05: Option<String>,
    /// Nostr relays.
    relays: Vec<String>,
    /// Physical addresses, e.g. general, billing, shipping, etc.
    addresses: Vec<(ContactPurpose, String)>,
    /// App ids, eg. phone, email, signal, etc.
    app_ids: Vec<(ContactApp, ContactPurpose, String)>,
}

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum ContactPurpose {
    Billing,
    General,
    Shipping,
    Custom(String),
}

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum ContactApp {
    Email,
    Phone,
    Custom(String),
}

impl Contact {
    pub fn new(npub: PublicKey, display_name: Option<String>) -> Self {
        Self {
            npub,
            display_name,
            nostr_nip05: None,
            relays: vec![],
            addresses: vec![],
            app_ids: vec![],
        }
    }

    pub fn display_name(&self) -> Option<String> {
        self.display_name.clone()
    }

    pub fn set_display_name(&mut self, display_name: String) {
        if !display_name.is_empty() {
            self.display_name = Some(display_name);
        } else {
            self.display_name = None;
        }
    }

    pub fn name(&self) -> String {
        if self.display_name.is_some() {
            self.display_name.as_ref().unwrap().to_string()
        } else if self.nostr_nip05.is_some() {
            self.nostr_nip05.as_ref().unwrap().to_string()
        } else {
            self.npub()
                .to_bech32()
                .expect("unable to convert npub to bech32")
        }
    }

    pub fn npub(&self) -> PublicKey {
        self.npub
    }

    pub fn relays(&self) -> &[String] {
        &self.relays
    }

    pub fn add_relays(&mut self, relays: Vec<String>) {
        self.relays.extend(relays);
    }

    pub fn remove_relays(&mut self, relays: Vec<String>) {
        self.relays.retain(|r| !relays.contains(r));
    }
}

#[derive(Debug)]
pub struct ContactName(pub Contact);
impl Display for ContactName {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.name())
    }
}

#[derive(
    Serialize, Deserialize, RedbSerdeValue, Default, Debug, PartialOrd, Ord, PartialEq, Eq, Clone,
)]
pub struct ContactAccounts {
    asset_account_id: Option<AccountId>,
    liability_account_id: Option<AccountId>,
}

impl ContactAccounts {
    pub fn new(
        asset_account_id: Option<AccountId>,
        liability_account_id: Option<AccountId>,
    ) -> Self {
        ContactAccounts {
            asset_account_id,
            liability_account_id,
        }
    }

    pub fn asset_account_id(&self) -> Option<AccountId> {
        self.asset_account_id.clone()
    }

    pub fn set_asset_account_id(&mut self, asset_account_id: Option<AccountId>) {
        self.asset_account_id = asset_account_id;
    }

    pub fn liability_account_id(&self) -> Option<AccountId> {
        self.liability_account_id.clone()
    }

    pub fn set_liability_account_id(&mut self, liability_account_id: Option<AccountId>) {
        self.liability_account_id = liability_account_id;
    }
}
