// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::ulid_id;
use nostr_sdk::PublicKey;
use redb_derive::RedbSerdeValue;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

ulid_id!(CatalogItemId);

/// A catalog item
#[derive(
    Debug, Serialize, Deserialize, Hash, PartialOrd, Ord, PartialEq, Eq, Clone, RedbSerdeValue,
)]
#[non_exhaustive] // In the future private fields may be added, so force construction with `CatalogItem::new`.
pub struct CatalogItem {
    /// Item id
    id: CatalogItemId,
    /// Seller's npub
    seller_npub: PublicKey,
    /// Item number, human readable
    number: String,
    /// Units
    units: String,
    /// Default unit price in base system currency
    unit_price: Decimal,
    /// Description
    description: String,
}

impl CatalogItem {
    pub fn new<S: Into<String>>(
        seller_npub: PublicKey,
        number: S,
        units: S,
        unit_price: Decimal,
        description: S,
    ) -> Self {
        CatalogItem {
            id: CatalogItemId::new(),
            seller_npub,
            number: number.into(),
            units: units.into(),
            unit_price,
            description: description.into(),
        }
    }

    pub fn id(&self) -> CatalogItemId {
        self.id
    }

    pub fn seller_npub(&self) -> PublicKey {
        self.seller_npub
    }

    pub fn number(&self) -> &str {
        &self.number
    }

    pub fn set_number<S: Into<String>>(&mut self, number: S) {
        self.number = number.into();
    }

    pub fn units(&self) -> &str {
        &self.units
    }

    pub fn set_units<S: Into<String>>(&mut self, units: S) {
        self.units = units.into();
    }

    pub fn unit_price(&self) -> Decimal {
        self.unit_price
    }

    pub fn set_unit_price(&mut self, price: Decimal) {
        self.unit_price = price;
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn set_description<S: Into<String>>(&mut self, description: S) {
        self.description = description.into();
    }
}
