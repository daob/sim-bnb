//! Money as integer euro cents, and the game ledger.
//!
//! No floats ever touch the ledger. Convert a computed float price with
//! [`Cents::from_euros_f64`] once, at the edge, and keep cents from there on.

use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

/// An amount of money in euro cents. Negative means money out.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Cents(pub i64);

impl Cents {
    /// Zero.
    pub const ZERO: Cents = Cents(0);

    /// Whole euros.
    pub const fn euros(e: i64) -> Cents {
        Cents(e * 100)
    }

    /// Round a float euro amount to the nearest cent (half away from zero).
    pub fn from_euros_f64(e: f64) -> Cents {
        Cents((e * 100.0).round() as i64)
    }

    /// As float euros (for display and demand maths only, never for bookkeeping).
    pub fn as_euros_f64(self) -> f64 {
        self.0 as f64 / 100.0
    }

    /// Multiply by a rate given in basis points (1% = 100 bp), rounding half away from zero.
    /// Use this for VAT, commission and tax lines so they stay exact.
    pub fn mul_bp(self, bp: i64) -> Cents {
        let n = self.0 as i128 * bp as i128;
        let q = n / 10_000;
        let r = n % 10_000;
        let adj = if r.abs() * 2 >= 10_000 { n.signum() } else { 0 };
        Cents((q + adj) as i64)
    }

    /// Absolute value.
    pub fn abs(self) -> Cents {
        Cents(self.0.abs())
    }
}

impl Add for Cents {
    type Output = Cents;
    fn add(self, o: Cents) -> Cents {
        Cents(self.0 + o.0)
    }
}
impl AddAssign for Cents {
    fn add_assign(&mut self, o: Cents) {
        self.0 += o.0;
    }
}
impl Sub for Cents {
    type Output = Cents;
    fn sub(self, o: Cents) -> Cents {
        Cents(self.0 - o.0)
    }
}
impl SubAssign for Cents {
    fn sub_assign(&mut self, o: Cents) {
        self.0 -= o.0;
    }
}
impl Neg for Cents {
    type Output = Cents;
    fn neg(self) -> Cents {
        Cents(-self.0)
    }
}
impl Mul<i64> for Cents {
    type Output = Cents;
    fn mul(self, k: i64) -> Cents {
        Cents(self.0 * k)
    }
}
impl std::iter::Sum for Cents {
    fn sum<I: Iterator<Item = Cents>>(iter: I) -> Cents {
        iter.fold(Cents::ZERO, Add::add)
    }
}

impl fmt::Display for Cents {
    /// Formats as `€1,234.56` or `−€12.00`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let neg = self.0 < 0;
        let abs = self.0.unsigned_abs();
        let euros = abs / 100;
        let cents = abs % 100;
        let digits = euros.to_string();
        let mut grouped = String::new();
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(ch);
        }
        write!(f, "{}€{}.{:02}", if neg { "−" } else { "" }, grouped, cents)
    }
}

/// Ledger accounts. Positive amounts are income, negative are costs.
/// Add variants at the end only (saves store them by name, but keep order stable anyway).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Account {
    /// Nightly room revenue (incl. VAT when off KOR).
    RoomRevenue,
    /// Extras: bike hire, late checkout.
    Extras,
    /// Tourist tax collected from guests (liability, paid on quarterly).
    TouristTaxCollected,
    /// Tourist tax paid to the municipality.
    TouristTaxPaid,
    /// Platform commission.
    PlatformFees,
    /// Payment processing on direct bookings.
    PaymentFees,
    /// Breakfast food.
    Breakfast,
    /// Toiletries.
    Toiletries,
    /// Utilities per occupied room-night.
    Utilities,
    /// Laundry and supplies, DIY or service.
    Laundry,
    /// Paid help: cleaner, innsitter, teen pocket money.
    Staff,
    /// Fixed monthly costs (insurance, software, licences).
    Fixed,
    /// Repairs and maintenance.
    Maintenance,
    /// Upgrades and furnishing (capital spend).
    Upgrades,
    /// Permit and setup fees.
    Fees,
    /// Fines.
    Fines,
    /// VAT paid to (negative) or reclaimed from (positive) the tax office.
    Vat,
    /// Income tax and health contribution.
    IncomeTax,
    /// Partner's net salary.
    PartnerIncome,
    /// Host's other job, if kept.
    HostIncome,
    /// Mortgage, groceries, school and other household costs.
    HouseholdCosts,
    /// Overdraft and loan interest.
    Interest,
    /// Loan principal in (positive) or repaid (negative).
    Loan,
    /// Refunds and cancellation payouts.
    Refunds,
    /// Anything else.
    Other,
}

impl Account {
    /// True for accounts that belong to the B&B business (used for profit and the KOR test),
    /// false for household and financing lines.
    pub fn is_business(self) -> bool {
        !matches!(
            self,
            Account::PartnerIncome
                | Account::HostIncome
                | Account::HouseholdCosts
                | Account::Loan
                | Account::IncomeTax
        )
    }

    /// True for business accounts that count toward taxable profit. Fines (boetes) are
    /// business costs but not deductible in the Netherlands; `Other` income is taxable.
    pub fn is_taxable(self) -> bool {
        self.is_business() && self != Account::Fines
    }
}

/// One posted line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    /// Day it was posted.
    pub day: Day,
    /// Which account.
    pub account: Account,
    /// Signed amount; positive is money in.
    pub amount: Cents,
    /// Short human-readable memo ("Booking #12, 2 nights").
    pub memo: String,
}

/// The household's cash book. Cash balance = sum of all entries + opening balance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Ledger {
    /// Opening cash.
    pub opening: Cents,
    entries: Vec<LedgerEntry>,
    balance: Cents,
}

impl Ledger {
    /// A ledger with an opening balance.
    pub fn new(opening: Cents) -> Self {
        Ledger {
            opening,
            entries: Vec::new(),
            balance: opening,
        }
    }

    /// Post a line and update the balance.
    pub fn post(&mut self, day: Day, account: Account, amount: Cents, memo: impl Into<String>) {
        self.balance += amount;
        self.entries.push(LedgerEntry {
            day,
            account,
            amount,
            memo: memo.into(),
        });
    }

    /// All posted lines, in posting order (read-only: post with [`Ledger::post`]).
    pub fn entries(&self) -> &[LedgerEntry] {
        &self.entries
    }

    /// Current cash.
    pub fn balance(&self) -> Cents {
        self.balance
    }

    /// Sum of one account over an inclusive day range.
    pub fn sum(&self, account: Account, from: Day, to: Day) -> Cents {
        self.entries
            .iter()
            .filter(|e| e.account == account && e.day >= from && e.day <= to)
            .map(|e| e.amount)
            .sum()
    }

    /// Sum of all business accounts over an inclusive day range (profit before income tax).
    pub fn business_profit(&self, from: Day, to: Day) -> Cents {
        self.entries
            .iter()
            .filter(|e| e.account.is_business() && e.day >= from && e.day <= to)
            .map(|e| e.amount)
            .sum()
    }

    /// Taxable business profit over an inclusive day range: [`Ledger::business_profit`]
    /// without fines, which are not deductible (see [`Account::is_taxable`]).
    pub fn taxable_profit(&self, from: Day, to: Day) -> Cents {
        self.entries
            .iter()
            .filter(|e| e.account.is_taxable() && e.day >= from && e.day <= to)
            .map(|e| e.amount)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn display() {
        assert_eq!(Cents(123_456).to_string(), "€1,234.56");
        assert_eq!(Cents(-1200).to_string(), "−€12.00");
        assert_eq!(Cents(5).to_string(), "€0.05");
    }

    #[test]
    fn basis_points_round_half_away() {
        assert_eq!(Cents(1000).mul_bp(2100), Cents(210));
        assert_eq!(Cents(5).mul_bp(5000), Cents(3)); // 2.5 → 3
        assert_eq!(Cents(-5).mul_bp(5000), Cents(-3));
    }

    #[test]
    fn fines_are_not_deductible_and_other_income_is_taxable() {
        let mut l = Ledger::new(Cents::ZERO);
        l.post(Day(1), Account::RoomRevenue, Cents::euros(1000), "x");
        l.post(Day(1), Account::Fines, Cents::euros(-1500), "fine");
        l.post(Day(1), Account::Other, Cents::euros(200), "card windfall");
        l.post(Day(1), Account::PartnerIncome, Cents::euros(3000), "salary");
        assert_eq!(l.business_profit(Day(0), Day(9)), Cents::euros(-300));
        assert_eq!(l.taxable_profit(Day(0), Day(9)), Cents::euros(1200));
    }

    proptest! {
        #[test]
        fn balance_is_opening_plus_entries(amounts in proptest::collection::vec(-100_000i64..100_000, 0..50)) {
            let mut l = Ledger::new(Cents::euros(9000));
            for (i, a) in amounts.iter().enumerate() {
                l.post(Day(i as u32), Account::Other, Cents(*a), "x");
            }
            let total: i64 = amounts.iter().sum();
            prop_assert_eq!(l.balance(), Cents(900_000 + total));
        }
    }
}
