use crate::ulid_id;
use chrono::{DateTime, Utc};
use redb_derive::RedbSerdeValue;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt::Display;
use std::ops::Neg;

ulid_id!(AccountId);

/// General ledger account number.
pub type AccountNumber = u32;

/// General ledger account types.
#[derive(Serialize, Deserialize, Ord, PartialOrd, Debug, Clone, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AccountType {
    /// Asset account.
    ///
    /// Has a positive (debit) balance.
    ///
    /// Current Assets (converted to cash within 1 year):
    ///
    /// Cash and Cash Equivalents - checking accounts, savings, money market accounts.
    /// Accounts Receivable - money owed by customers
    /// Inventory - goods for sale or raw materials
    /// Prepaid Expenses - insurance, rent, or other expenses paid in advance
    /// Short-term Investments - CDs, treasury bills
    ///
    /// Non-Current Assets (long-term):
    ///
    /// Property, Plant & Equipment (PP&E) - buildings, land, machinery, vehicles
    /// Less: Accumulated Depreciation - reduces PP&E value over time
    /// Intangible Assets - patents, trademarks, goodwill
    /// Long-term Investments - stocks, bonds held for >1 year
    Asset,
    /// Liability account.
    ///
    /// Has a negative (credit) balance.
    ///
    /// Current Liabilities (due within 1 year):
    ///
    /// Accounts Payable - money owed to suppliers
    /// Accrued Expenses - wages, taxes, utilities owed but not yet paid
    /// Short-term Loans - lines of credit, current portion of long-term debt
    /// Unearned Revenue - customer payments received before delivering goods/services
    ///
    /// Non-Current Liabilities (long-term):
    ///
    /// Long-term Debt - mortgages, equipment loans, SBA loans
    /// Notes Payable - promissory notes due after 1 year
    /// Deferred Tax Liabilities - taxes owed in future periods
    Liability,
    /// Equity account.
    ///
    /// Has a negative (credit) balance.
    ///
    /// Owner's Equity (sole proprietorship) or Capital (partnership)
    /// Common Stock (corporation)
    /// Retained Earnings - accumulated profits kept in the business
    /// Additional Paid-in Capital - investor contributions above par value
    Equity,
    /// Revenue (Income) account.
    ///
    /// Has a negative (credit) balance.
    ///
    /// Sales Revenue:
    ///
    /// Sales Revenue - income from selling goods or services
    /// Service Revenue - income from providing services
    /// Interest Income - earnings from investments or loans
    /// Other Revenue - miscellaneous income sources
    ///
    /// Sales Adjustments:
    ///
    /// Sales Returns and Allowances - refunds and discounts given
    /// Sales Discounts - early payment discounts offered
    /// Net Sales = Gross Sales - Returns - Allowances - Discounts
    Revenue,
    /// Expense account.
    ///
    /// Has a positive (debit) balance.
    ///
    /// Cost of Goods Sold (COGS):
    ///
    /// Beginning Inventory
    /// Purchases - raw materials or goods for resale
    /// Direct Labor - wages for production workers
    /// Manufacturing Overhead - factory utilities, rent, equipment
    /// Ending Inventory (subtracted)
    /// Cost of Goods Sold = Beginning Inventory + Purchases - Ending Inventory
    ///
    /// Operating Expenses:
    /// Selling Expenses:
    ///
    /// Advertising and Marketing
    /// Sales Commissions
    /// Shipping and Delivery
    /// Trade Shows and Promotion
    ///
    /// General & Administrative Expenses:
    ///
    /// Salaries and Wages - administrative staff
    /// Rent - office space
    /// Utilities - electricity, water, internet
    /// Insurance - general liability, professional
    /// Office Supplies
    /// Professional Fees - legal, accounting, consulting
    /// Depreciation - equipment, vehicles, buildings
    /// Bad Debt Expense - uncollected accounts receivable
    /// Travel and Entertainment
    /// Bank Fees
    /// Software and Technology
    ///
    /// Non-Operating Expenses:
    ///
    /// Interest Expense - loan and credit card interest
    /// Other Expenses - one-time or unusual costs
    Expense,
}

impl AccountType {
    // Applies the account type's sign convention to a decimal value.
    pub fn apply_sign(self, amount: Decimal) -> Decimal {
        match self {
            AccountType::Asset => amount,
            AccountType::Liability => amount.neg(),
            AccountType::Equity => amount.neg(),
            AccountType::Revenue => amount.neg(),
            AccountType::Expense => amount,
        }
    }
}

impl Display for AccountType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl AccountType {
    /// Is the account used in the balance sheet report.
    ///
    /// Total Assets = Total Liabilities + Total Equity
    pub fn balance_sheet(&self) -> bool {
        matches!(
            self,
            AccountType::Asset | AccountType::Equity | AccountType::Liability
        )
    }

    /// Is the account used in the income statement report.
    ///
    /// Operating Income = Gross Profit - Operating Expenses
    pub fn income_statement(&self) -> bool {
        matches!(self, AccountType::Expense | AccountType::Revenue)
    }

    pub fn positive_balance(&self) -> bool {
        matches!(self, AccountType::Asset | AccountType::Expense)
    }
}

/// General ledger Account.
#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, Clone, Eq, PartialEq)]
pub struct Account {
    id: AccountId,
    number: AccountNumber,
    description: String,
    account_type: AccountType,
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

    pub fn id(&self) -> AccountId {
        self.id
    }

    pub fn number(&self) -> AccountNumber {
        self.number
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn account_type(&self) -> AccountType {
        self.account_type.clone()
    }
}

impl Ord for Account {
    fn cmp(&self, other: &Self) -> Ordering {
        // Compare account_type first, then number
        self.account_type
            .cmp(&other.account_type)
            .then_with(|| self.number.cmp(&other.number))
    }
}

impl PartialOrd for Account {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// impl Ord for Account {
//     fn cmp(&self, other: &Self) -> Ordering {
//         // First compare by account type
//         match self.account_type.cmp(&other.account_type) {
//             // If account types are equal, compare by number
//             Ordering::Equal => self.number.cmp(&other.number),
//             // Otherwise compare by account type
//             ordering => ordering,
//         }
//     }
// }

// impl PartialOrd for Account {
//     fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
//         // First compare by account type
//         match self.account_type.partial_cmp(&other.account_type) {
//             // If account types are equal, compare by number
//             Some(Ordering::Equal) => self.number.partial_cmp(&other.number),
//             // Otherwise compare by account type
//             ordering => ordering,
//         }
//     }
// }

ulid_id!(AccountEntryId);

/// General ledger account entry.
#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, Clone, Eq, PartialEq)]
pub struct AccountEntry {
    id: AccountEntryId,
    /// Ledger account id.
    account_id: AccountId,
    /// Effective date and time.
    date: DateTime<Utc>,
    /// Currency amount.
    amount: Decimal,
    /// Brief explanation of the entry purpose.
    description: String,
    /// Source module
    source: SourceModule,
}

impl AccountEntry {
    pub fn new(
        account: &Account,
        date: DateTime<Utc>,
        amount: Decimal,
        description: String,
        source: SourceModule,
    ) -> Self {
        let id = AccountEntryId::new();
        let account_id = account.id();
        let amount = account.account_type().apply_sign(amount);
        AccountEntry {
            id,
            account_id,
            date,
            amount,
            description,
            source,
        }
    }

    pub fn id(&self) -> AccountEntryId {
        self.id
    }

    pub fn account_id(&self) -> AccountId {
        self.account_id
    }

    pub fn date(&self) -> DateTime<Utc> {
        self.date
    }

    pub fn amount(&self) -> Decimal {
        self.amount
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn source(&self) -> &SourceModule {
        &self.source
    }
}

#[derive(Serialize, Deserialize, RedbSerdeValue, Debug, Clone, Eq, PartialEq)]
pub enum SourceModule {
    Invoice,
    Payment,
}

// pub trait Transaction {
//     /// effective date and time of the transaction
//     fn date(&self) -> DateTime<Utc>;
//     fn description(&self) -> String;
//     fn offset_account_id(&self) -> AccountId;
//     fn offset_amount(&self) -> Decimal;
//     /// A list of balanced entries for this transaction.
//     fn entries(&self) -> Vec<Entry>;
// }

#[cfg(test)]
pub mod test {
    use super::AccountType::*;
    use super::*;

    #[test]
    fn test_ord_accounts() {
        let acct1 = Account::new(5000, "Cost of Goods Sold", Expense);
        let acct2 = Account::new(2000, "Accounts Payable", Liability);
        let acct3 = Account::new(1030, "Accounts Receivable", Asset);
        let acct4 = Account::new(1010, "Cash", Asset);
        let acct5 = Account::new(1020, "Bitcoin", Asset);
        let mut accounts = vec![
            acct1.clone(),
            acct2.clone(),
            acct3.clone(),
            acct4.clone(),
            acct5.clone(),
        ];
        accounts.sort();
        dbg!(&accounts);
        assert_eq!(accounts, vec![acct4, acct5, acct3, acct2, acct1]);
    }
}
