use crate::invoice::types::InvoiceId;
use crate::payment::types::BtcPaymentId;
use crate::ulid_id;
use chrono::{DateTime, Utc};
use redb_derive::{DisplayEnum, RedbSerdeKey, RedbSerdeValue};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

ulid_id!(AccountId);

/// Account number.
pub type AccountNumber = u32;

/// Account type.
#[derive(Serialize, Deserialize, Ord, PartialOrd, Debug, Clone, Eq, PartialEq)]
pub enum AccountType {
    /// Balance sheet account.
    Balance(BalanceAccountType),
    /// Income statement account.
    Income(IncomeAccountType),
}

/// Balance sheet account type.
#[derive(Serialize, Deserialize, DisplayEnum, Ord, PartialOrd, Debug, Clone, Eq, PartialEq)]
pub enum BalanceAccountType {
    // positive balance
    Assets,
    // negative balance
    Equity,
    // negative balance
    Liabilities,
}

/// Income statement account type.
#[derive(Serialize, Deserialize, DisplayEnum, Ord, PartialOrd, Debug, Clone, Eq, PartialEq)]
pub enum IncomeAccountType {
    // positive balance
    Expense,
    // negative balance
    Revenue,
}

/// Account
#[derive(Serialize, Deserialize, RedbSerdeValue, RedbSerdeKey, Debug, Clone, Eq, PartialEq)]
pub struct Account {
    pub id: AccountId,
    pub number: AccountNumber,
    pub description: String,
    pub account_type: AccountType,
}

impl Account {
    pub fn new<S: Into<String>>(
        number: AccountNumber,
        description: S,
        account_type: AccountType,
    ) -> Self {
        Account {
            id: AccountId::new(),
            number,
            description: description.into(),
            account_type,
        }
    }
}

impl Ord for Account {
    fn cmp(&self, other: &Self) -> Ordering {
        // First compare by account type
        match self.account_type.cmp(&other.account_type) {
            // If account types are equal, compare by number
            Ordering::Equal => self.number.cmp(&other.number),
            // Otherwise compare by account type
            ordering => ordering,
        }
    }
}

impl PartialOrd for Account {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        // First compare by account type
        match self.account_type.partial_cmp(&other.account_type) {
            // If account types are equal, compare by number
            Some(Ordering::Equal) => self.number.partial_cmp(&other.number),
            // Otherwise compare by account type
            ordering => ordering,
        }
    }
}

ulid_id!(EntryId);

/// Account entry.
#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, Clone, Eq, PartialEq)]
pub struct Entry {
    id: EntryId,
    account_id: AccountId,
    tx_id: TxId,
    // invoice date and time
    date: DateTime<Utc>,
    /// currency amount
    amount: Decimal,
}

#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, Clone, Eq, PartialEq)]
pub enum TxId {
    ApInvoice(InvoiceId),
    ArInvoice(InvoiceId),
    BtcPayment(BtcPaymentId),
}

impl Entry {
    pub fn new(account_id: AccountId, tx_id: TxId, date: DateTime<Utc>, amount: Decimal) -> Self {
        Entry {
            id: EntryId::new(),
            account_id,
            tx_id,
            date,
            amount,
        }
    }
}

pub trait Transaction {
    /// effective date and time of the transaction
    fn date(&self) -> DateTime<Utc>;
    fn description(&self) -> String;
    fn offset_account_id(&self) -> AccountId;
    fn offset_amount(&self) -> Decimal;
    fn entries(&self) -> Vec<Entry>;
}

#[cfg(test)]
pub mod test {
    use super::AccountType::*;
    use super::BalanceAccountType::*;
    use super::IncomeAccountType::*;
    use super::*;

    #[test]
    fn test_ord_accounts() {
        let acct1 = Account::new(5000, "Cost of Goods Sold", Balance(Liabilities));
        let acct2 = Account::new(2000, "Accounts Payable (BTC)", Income(Revenue));
        let acct3 = Account::new(1010, "Accounts Receivable (USD)", Balance(Assets));
        let acct4 = Account::new(1000, "Cash (BTC)", Balance(Assets));
        let mut accts = vec![acct1.clone(), acct2.clone(), acct3.clone(), acct4.clone()];
        accts.sort();
        dbg!(&accts);
        assert_eq!(accts, vec![acct4, acct3, acct1, acct2]);
    }
}
