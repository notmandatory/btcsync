// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod cli;
mod db;
pub mod types;

use crate::config::Config;
use crate::contact::ContactService;
use crate::cost_basis::{CostBasisService, types::ExchangeRateSource};
use crate::invoice::InvoiceService;
use crate::invoice::types::{Invoice, InvoiceId, PaymentMethod};
use crate::payment::db::BtcPaymentDb;
use crate::payment::types::BtcPayment;
use bdk_wallet::PersistedWallet;
use bdk_wallet::bitcoin::{Amount, FeeRate};
use bdk_wallet::rusqlite::Connection;
use chrono::Utc;
use nostr_sdk::PublicKey;
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

pub(super) struct BtcPaymentService<'db> {
    db: BtcPaymentDb<'db>,
    cost_basis_service: CostBasisService<'db>,
    contact_service: ContactService<'db>,
    invoice_service: InvoiceService<'db>,
}

impl<'db> BtcPaymentService<'db> {
    pub fn new(db: &'db Database) -> Self {
        BtcPaymentService {
            db: BtcPaymentDb::new(db),
            cost_basis_service: CostBasisService::new(db),
            contact_service: ContactService::new(db),
            invoice_service: InvoiceService::new(db),
        }
    }

    pub fn new_batch(
        &self,
        config: &Config,
        wallet: &mut PersistedWallet<Connection>,
        wallet_name: String,
        fee_rate: FeeRate,
        ap_invoices: Vec<Invoice>,
    ) -> BtcPayment {
        // look up invoice, get payment address, lookup exchange rate, calc btc amount
        let date = Utc::now();
        let address_amounts = ap_invoices
            .iter()
            .flat_map(|invoice| {
                // TODO validate invoice should be paid
                let total = invoice.total();
                invoice
                    .payment_methods()
                    .iter()
                    .filter_map(|pm| match pm {
                        PaymentMethod::Bitcoin {
                            percent,
                            address,
                            source,
                        } => {
                            let rate = match source {
                                ExchangeRateSource::CoindeskDayOpen => {
                                    let currency = config.fiat(&wallet_name).currency;
                                    let coindesk_apikey = config.coindesk_apikey();
                                    // get exchange rate for date_time and rate source
                                    self.cost_basis_service.get_day_open(
                                        coindesk_apikey,
                                        currency,
                                        date,
                                    )
                                }
                                ExchangeRateSource::CoindeskSpot => {
                                    todo!()
                                }
                                ExchangeRateSource::Custom(_) => {
                                    todo!()
                                }
                            };
                            dbg!(&total);
                            dbg!(&percent);
                            dbg!(&rate);
                            let btc_amount =
                                ((total * (percent / Decimal::from(100))) / rate).round_dp(8);
                            dbg!(&btc_amount);
                            let btc_amount = btc_amount
                                .to_f64()
                                .expect("error converting decimal btc amount to f64");
                            dbg!(&btc_amount);
                            let amount = Amount::from_btc(btc_amount)
                                .expect("error converting f64 btc amount to amount");
                            Some((address.script_pubkey(), amount))
                        }
                        PaymentMethod::Wire { .. } => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        // create psbt with output for invoice total to seller payment address
        let mut builder = wallet.build_tx();
        builder.fee_rate(fee_rate).set_recipients(address_amounts);
        let psbt = builder.finish().expect("could not build psbt from wallet");
        dbg!(&psbt.to_string());
        // TODO add btc sell records??
        let ap_invoice_ids = ap_invoices
            .iter()
            .map(|invoice| (invoice.seller_npub(), invoice.id()))
            .collect();
        let payment = BtcPayment::new(wallet_name, date, psbt, ap_invoice_ids);
        self.db.insert_btc_payment(&payment);
        payment
    }

    pub fn get_payments(&self) -> Vec<BtcPayment> {
        self.db.get_payments()
    }

    pub fn get_payment_for_invoice(
        &self,
        seller_npub: PublicKey,
        invoice_id: InvoiceId,
    ) -> Option<BtcPayment> {
        self.db.get_btc_payment_by_invoice(seller_npub, invoice_id)
    }
}
