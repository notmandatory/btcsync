// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use redb::Database;

pub(super) struct BtcPaymentDb<'db>(&'db Database);

impl<'db> BtcPaymentDb<'db> {
    pub fn new(db: &'db Database) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            // write_tx
            //     .open_table(crate::invoice::db::AP_INVOICE_ID_TABLE)
            //     .expect("failed to open ap invoice id table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        BtcPaymentDb(db)
    }
}
