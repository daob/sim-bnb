//! Household finances beyond single ledger lines: overdraft, loans and bank meetings.
//! Owner: `sim-rules` (money flows and tax live together). GDD: "Economy" (Cash and failure).

use crate::money::{Cents, Ledger};
use crate::time::Day;
use serde::{Deserialize, Serialize};

/// A loan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loan {
    /// Outstanding principal.
    pub principal: Cents,
    /// Yearly interest in basis points (700 = 7%).
    pub rate_bp: i64,
    /// Monthly repayment.
    pub monthly: Cents,
    /// Day taken.
    pub since: Day,
}

/// Saved finance state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct FinanceState {
    /// The cash book. `ledger.balance()` is the household's cash.
    pub ledger: Ledger,
    /// Loans.
    pub loans: Vec<Loan>,
    /// Consecutive days overdrawn.
    pub overdrawn_days: u32,
    /// Days on which the bank called a meeting.
    pub bank_meetings: Vec<Day>,
}

/// Finance tuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FinanceTuning {
    /// Starting savings (€9,000).
    pub start_cash: Cents,
    /// Overdraft limit (−€2,500).
    pub overdraft_limit: Cents,
    /// Overdraft interest per month in basis points (100 = 1%).
    pub overdraft_rate_bp_month: i64,
    /// Days overdrawn before a bank meeting (60).
    pub bank_meeting_days: u32,
    /// Loan rate in basis points per year (700).
    pub loan_rate_bp: i64,
    /// Fixed business costs per month (€80).
    pub fixed_month: Cents,
    /// Utilities per occupied room-night, summer and winter (Nov–Mar).
    pub utilities_night: (Cents, Cents),
    /// Maintenance reserve share of revenue, basis points (300).
    pub maintenance_reserve_bp: i64,
}

impl Default for FinanceTuning {
    fn default() -> Self {
        FinanceTuning {
            start_cash: Cents::euros(9000),
            overdraft_limit: Cents::euros(-2500),
            overdraft_rate_bp_month: 100,
            bank_meeting_days: 60,
            loan_rate_bp: 700,
            fixed_month: Cents::euros(80),
            utilities_night: (Cents::euros(4), Cents::euros(6)),
            maintenance_reserve_bp: 300,
        }
    }
}
