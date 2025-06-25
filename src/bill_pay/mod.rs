// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod db;

use crate::bill_pay::db::BtcPaymentDb;
use crate::config::Config;
use crate::contact::ContactService;
use crate::cost_basis::{CostBasisService, ExchangeRateSource, get_day_open};
use crate::invoice::{Invoice, InvoiceService, PaymentMethod};
use bdk_wallet::PersistedWallet;
use bdk_wallet::bitcoin::{Amount, FeeRate, Psbt};
use bdk_wallet::rusqlite::Connection;
use chrono::{DateTime, Utc};
use nostr_sdk::PublicKey;
use redb::Database;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};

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
    ) -> BtcPaymentBatch {
        // look up invoice, get payment address, lookup exchange rate, calc btc amount
        let date_time = Utc::now();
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
                                    get_day_open(
                                        &self.cost_basis_service,
                                        coindesk_apikey,
                                        currency,
                                        date_time,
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
            .map(|invoice| (invoice.seller(), invoice.number().to_string()))
            .collect();
        BtcPaymentBatch {
            number: "PAY-???".to_string(),
            status: Status::New,
            wallet_name,
            date: date_time,
            psbt,
            ap_invoice_ids,
        }
    }
}

/// A bitcoin transaction that pays multiple vendor invoices due at the same time from a given
/// bitcoin wallet. Each invoice has a bitcoin address to send payment to as specified by its
/// payment method.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct BtcPaymentBatch {
    // batch number
    number: String,
    // status
    status: Status,
    // wallet name
    wallet_name: String,
    // payment date and time
    date: DateTime<Utc>,
    // partially or fully signed transaction
    psbt: Psbt,
    // invoices paid (seller npub, invoice number)
    ap_invoice_ids: Vec<(PublicKey, String)>,
}

// TODO add function to calc batch tx fee from PSBT

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
pub enum Status {
    New,
    /// PSBT sent to signers
    Sent,
    /// PSBT partially signed
    Signing,
    /// PSBT fully signed and finalized
    Signed,
    /// bitcoin Tx broadcast
    Broadcast,
    /// bitcoin Tx confirming 1..6 blocks deep
    Pending,
    /// bitcoin Tx confirmed > 6 blocks deep
    Confirmed,
    /// buyer voided before broadcast (or double spent input?)
    Void,
}

#[cfg(test)]
mod test {
    use crate::config::BankConfig;
    use crate::cost_basis::ExchangeRateSource::CoindeskDayOpen;
    use crate::invoice::{DueDate, Invoice, InvoiceItem, PaymentMethod};
    use bdk_wallet::bitcoin::Address;
    use bdk_wallet::bitcoin::Network::Regtest;
    use bdk_wallet::{AddressInfo, KeychainKind, Wallet};
    use chrono::Utc;
    use nostr_sdk::{Keys, PublicKey};
    use rust_decimal::Decimal;

    const EXT_DESCRIPTOR: &str = "wpkh([ffc692ad/84h/1h/0h]tpubDCF827rP9YhEiyYdkxnCTNZwfVR8zDHP2PKXd3AkSM9hpnab1bHp9eJLniNCnqp754kb9PXrKSqMEQMUnNPkkFb6mstcqJbad12npTUJjMw/0/*)#s8gmlqd6";
    const INT_DESCRIPTOR: &str = "wpkh([ffc692ad/84h/1h/0h]tpubDCF827rP9YhEiyYdkxnCTNZwfVR8zDHP2PKXd3AkSM9hpnab1bHp9eJLniNCnqp754kb9PXrKSqMEQMUnNPkkFb6mstcqJbad12npTUJjMw/1/*)#pnd6z4az";

    fn ap_invoice(
        number: String,
        buyer: PublicKey,
        seller: PublicKey,
        amount: Decimal,
        btc_percent: Decimal,
        btc_address: Address,
    ) -> Invoice {
        let date = Utc::now();
        let due_date = DueDate::OnReceipt;
        let payment_methods = vec![
            PaymentMethod::Bitcoin {
                percent: btc_percent,
                address: btc_address,
                source: CoindeskDayOpen,
            },
            PaymentMethod::Wire {
                percent: Decimal::from(100) - btc_percent,
                bank_config: BankConfig {
                    name: "test seller bank".to_string(),
                    address: "test seller bank address".to_string(),
                    routing_number: "test routing".to_string(),
                    swift_bic_code: None,
                    account_holder_name: "test seller name".to_string(),
                    account_number: "test seller account".to_string(),
                },
            },
        ];
        let items = vec![InvoiceItem::new(Decimal::ONE, "ea", amount, "test item")];
        Invoice::new(
            number,
            seller,
            buyer,
            date,
            due_date,
            payment_methods,
            items,
        )
    }

    #[test]
    fn create_payment_from_invoices() {
        let buyer = Keys::generate();
        let seller = Keys::generate();
        let mut seller_wallet = Wallet::create(EXT_DESCRIPTOR, INT_DESCRIPTOR)
            .network(Regtest)
            .create_wallet_no_persist()
            .expect("Failed to create wallet");
        let _invoices = ["INV-001", "INV-002", "INV-003", "INV-004"].map(|num| {
            let AddressInfo {
                index: _,
                address,
                keychain: _,
            } = seller_wallet.reveal_next_address(KeychainKind::External);
            ap_invoice(
                num.to_string(),
                buyer.public_key,
                seller.public_key,
                Decimal::from(210),
                Decimal::from(50),
                address,
            )
        });
    }
}
