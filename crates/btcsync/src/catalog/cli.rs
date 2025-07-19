// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::catalog::types::CatalogItem;
use clap::Subcommand;
use dialoguer::Select;
use dialoguer::theme::ColorfulTheme;

/// Catalog sub-commands.
#[derive(Debug, Subcommand, Clone, PartialEq)]
#[command(rename_all = "snake")]
pub enum CatalogSubCommand {
    /// Add a new catalog item
    Add,
    /// Edit details for a catalog item
    Edit,
    /// Get summary list of catalog items
    List,
    /// Send catalog items to contacts
    Send,
}

pub fn catalog_item_input(catalog_items: &Vec<CatalogItem>) -> &CatalogItem {
    let items = catalog_items
        .iter()
        .map(|i| {
            format!(
                "{}: {} @ {} {}",
                i.number(),
                i.description(),
                i.unit_price(),
                i.units()
            )
        })
        .collect::<Vec<_>>();
    let item = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("select item")
        .items(items.as_slice())
        .default(0)
        .interact()
        .expect("invalid input due date");
    catalog_items.get(item).expect("invalid item")
}
