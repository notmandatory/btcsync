// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod cli;
mod db;
pub mod types;

use crate::bitcoin::TxStatus;
use crate::config::Config;
use crate::contact::ContactService;
use crate::cost_basis::{CostBasisService, types::ExchangeRateSource};
use crate::invoice::InvoiceService;
use crate::invoice::types::{Invoice, InvoiceId, PaymentMethod};
use crate::payment::db::BtcPaymentDb;
use crate::payment::types::{BtcPayment, BtcPaymentStatus};
use bdk_redb::Store;
use bdk_wallet::bitcoin::{Address, Amount, FeeRate, Txid};
use bdk_wallet::{PersistedWallet, TxDetails};
use chrono::Utc;
use nostr_sdk::PublicKey;
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use std::ops::Deref;
use std::sync::Arc;

pub(super) struct BtcPaymentService {
    db: BtcPaymentDb,
    cost_basis_service: CostBasisService,
    contact_service: ContactService,
    invoice_service: InvoiceService,
}

impl BtcPaymentService {
    pub fn new(db: Arc<Database>) -> Self {
        BtcPaymentService {
            db: BtcPaymentDb::new(db.clone()),
            cost_basis_service: CostBasisService::new(db.clone()),
            contact_service: ContactService::new(db.clone()),
            invoice_service: InvoiceService::new(db),
        }
    }

    pub fn new_payment(
        &self,
        config: &Config,
        wallet: &mut PersistedWallet<Store>,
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
                                ExchangeRateSource::Fixed(_) => {
                                    todo!()
                                }
                                ExchangeRateSource::Custom(_) => {
                                    todo!()
                                }
                            };
                            let btc_amount =
                                ((total * (percent / Decimal::from(100))) / rate).round_dp(8);
                            let btc_amount = btc_amount
                                .to_f64()
                                .expect("error converting decimal btc amount to f64");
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
        let mut payment = BtcPayment::new(wallet_name, date, ap_invoice_ids);
        payment.set_psbt(psbt);
        self.db.insert_btc_payment(&payment);
        payment
    }

    pub fn add_payment_from_tx(
        &self,
        config: &Config,
        wallet_name: String,
        tx_status: &TxStatus,
        tx_details: &TxDetails,
    ) -> Option<BtcPayment> {
        let (status, date_time) = match tx_status {
            TxStatus::Unconfirmed { date_time } => (BtcPaymentStatus::Unconfirmed, date_time),
            TxStatus::Confirming { date_time, .. } => (BtcPaymentStatus::Confirming, date_time),
            TxStatus::Confirmed { date_time, .. } => (BtcPaymentStatus::Confirmed, date_time),
        };
        let mut new_payment = BtcPayment::new(wallet_name, date_time.clone(), Vec::new());
        new_payment.set_btc_tx(tx_details.tx.deref().clone());
        new_payment.set_status(status);

        // check if invoices exists for wallet output addresses
        let found_invoices = tx_details
            .tx
            .output
            .iter()
            .filter_map(|output| {
                let address = Address::from_script(&output.script_pubkey, config.network())
                    .expect("failed to get script address");
                self.invoice_service.get_invoice_by_address(&address)
            })
            .collect::<Vec<_>>();
        dbg!(&found_invoices);
        found_invoices.iter().for_each(|invoice| {
            if let Some(mut payment) =
                self.get_payment_by_invoice(invoice.seller_npub(), invoice.id())
            {
                dbg!(&payment);
                // verify payment tx id matches
                if let Some(btc_tx) = payment.btc_tx() {
                    assert_eq!(btc_tx.compute_txid(), tx_details.txid);
                }
                // otherwise add txid to payment
                else {
                    payment.set_btc_tx((*tx_details.tx).clone());
                }
                // update payment status
                let payment_status = match tx_status {
                    TxStatus::Unconfirmed { .. } => BtcPaymentStatus::Unconfirmed,
                    TxStatus::Confirming { .. } => BtcPaymentStatus::Confirming,
                    TxStatus::Confirmed { .. } => BtcPaymentStatus::Confirmed,
                };
                payment.set_status(payment_status);
                // verify invoice is in payment
                if !payment
                    .invoice_ids()
                    .contains(&(invoice.seller_npub(), invoice.id()))
                {
                    dbg!(&(invoice.seller_npub(), invoice.id()));
                    // add missing invoice id
                    payment.add_invoice_id(invoice.seller_npub(), invoice.id());
                }
                self.insert_payment(&payment);
            } else {
                // create new payment
            }
        });

        Some(new_payment)
    }

    pub fn insert_payment(&self, payment: &BtcPayment) {
        self.db.insert_btc_payment(payment)
    }

    pub fn get_payments(&self) -> Vec<BtcPayment> {
        self.db.get_payments()
    }

    pub fn get_payment_by_txid(&self, txid: &Txid) -> Option<BtcPayment> {
        self.db.get_btc_payment_by_txid(txid)
    }

    pub fn get_payment_by_invoice(
        &self,
        seller_npub: PublicKey,
        invoice_id: InvoiceId,
    ) -> Option<BtcPayment> {
        self.db.get_btc_payment_by_invoice(seller_npub, invoice_id)
    }
}
