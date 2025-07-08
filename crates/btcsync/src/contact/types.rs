// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use nostr_sdk::{PublicKey, ToBech32};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct Contact {
    /// Nostr public key.
    npub: PublicKey,
    /// Display name.
    display_name: Option<String>,
    /// NIP-05 name.
    nostr_nip05: Option<String>,
    /// Nostr relays.
    relays: Vec<String>,
    /// Physical addresses, eg. general, billing, shipping, etc.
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

    pub fn name(&self) -> String {
        if self.display_name.is_some() {
            self.display_name.as_ref().unwrap().to_string()
        } else if self.nostr_nip05.is_some() {
            self.nostr_nip05.as_ref().unwrap().to_string()
        } else {
            self.npub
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

    pub fn summary(&self) {
        println!(
            "{}, Name: {}",
            self.npub
                .to_bech32()
                .expect("could not convert npub to bech32"),
            self.name(),
        )
    }
}

#[derive(Debug)]
pub struct ContactName(pub Contact);
impl Display for ContactName {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.name())
    }
}
