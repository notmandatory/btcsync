// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::account::types::{Account, AccountId};
use clap::Subcommand;
use dialoguer::theme::ColorfulTheme;
use dialoguer::{MultiSelect, Select};

/// Account sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum AccountSubCommand {
    /// Get details for an account
    Details,
    /// Add a new account
    Add,
    /// Get summary list of accounts
    List,
}

pub fn multi_accounts_input(
    prompt: &str,
    accounts: Vec<Account>,
    default_accounts: Vec<AccountId>,
) -> Vec<Account> {
    let items = accounts
        .iter()
        .map(|a| format!("{}: '{}' {}", a.number(), a.description(), a.account_type()))
        .collect::<Vec<_>>();
    let defaults = accounts
        .iter()
        .map(|a| default_accounts.contains(&a.id()))
        .collect::<Vec<_>>();
    let all_selected = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(&items[..])
        .defaults(&defaults[..])
        .interact()
        .expect("invalid accounts selected");
    all_selected
        .iter()
        .map(|p| accounts[*p].clone())
        .collect::<Vec<_>>()
}

pub fn single_account_input(
    prompt: &str,
    accounts: &Vec<Account>,
    default_account: Option<AccountId>,
) -> Option<Account> {
    let items = accounts
        .iter()
        .map(|a| format!("{}: '{}' {}", a.number(), a.description(), a.account_type()))
        .collect::<Vec<_>>();
    let default_index: Option<usize> = default_account
        .map(|da| {
            accounts.iter().enumerate().find_map(
                |(index, a)| {
                    if da == a.id() { Some(index) } else { None }
                },
            )
        })
        .flatten();
    let selected = if let Some(default) = default_index {
        Select::with_theme(&ColorfulTheme::default())
            .with_prompt(prompt)
            .items(&items[..])
            .default(default)
            .interact()
            .expect("invalid account selected")
    } else {
        Select::with_theme(&ColorfulTheme::default())
            .with_prompt(prompt)
            .items(&items[..])
            .interact()
            .expect("invalid account selected")
    };
    accounts.get(selected).cloned()
}
