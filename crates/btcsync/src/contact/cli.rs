// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::cli::{password_input, string_input};
use crate::config::Config;
use crate::contact::types::{Contact, ContactName, ContactPurpose};
use clap::Subcommand;
use dialoguer::Select;
use dialoguer::theme::ColorfulTheme;
use nostr_sdk::{Keys, PublicKey};

/// Contact sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum ContactSubCommand {
    /// Add a new npub contact
    Add,
    /// Edit details for a contact
    Edit,
    /// Add a new identity nsec contact
    Id,
    /// Get summary list of contacts
    List,
    /// Sync contacts with nostr relays
    Sync,
}

pub fn contact_input(prompt: &str, contacts: &[Contact]) -> Contact {
    let selections = contacts
        .iter()
        .map(|c| ContactName(c.clone()))
        .collect::<Vec<_>>();
    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .default(0)
        .items(&selections[..])
        .interact()
        .unwrap();

    //println!("Identity selected: {:?}", selections[selection]);
    selections[selection].0.clone()
}

pub fn new_identity_input(config: &Config) -> (Keys, String, Contact) {
    let items = &["Create", "Import"];
    let item = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("Missing nostr identity")
        .items(items)
        .default(0)
        .interact()
        .expect("invalid input due date");
    let keys = match item {
        0 => nostr_sdk::Keys::generate(),
        1 => {
            let nsec = string_input("nsec", "");
            nostr_sdk::Keys::parse(&nsec).expect("invalid nsec")
        }
        _ => unreachable!(),
    };
    let display_name = string_input("display name", "");
    let mut contact = Contact::new(keys.public_key, Some(display_name));
    let relays = &config.nostr().relays;
    contact.add_relays(relays.clone());
    let password = password_input("Password");
    (keys, password, contact)
}

pub fn new_contact_input() -> Contact {
    let npub = string_input("Npub", "");
    let npub = PublicKey::parse(&npub).expect("invalid npub");
    let display_name = string_input("Display Name", "");
    Contact::new(npub, Some(display_name))
}

pub fn address_input(
    prompt: &str,
    addresses: &[(ContactPurpose, String)],
) -> (ContactPurpose, String) {
    let selections = addresses
        .iter()
        .map(|a| format!("{:?}", a.0))
        .collect::<Vec<_>>();
    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(&selections[..])
        .interact()
        .unwrap();
    addresses[selection].clone()
}
