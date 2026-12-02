//! Turnover, the KOR cliff, VAT, the quarterly return and yearly income tax.
//! GDD: "Economy" (VAT and the KOR cliff, Income tax), "Balance targets".
//!
//! Turnover and VAT come from the ledger, so every subsystem's revenue and costs count
//! without having to report them: [`scan_ledger`] reads each new ledger line once.
//! Revenue lines (`RoomRevenue`, `Extras`, `Refunds`) add to `turnover_ytd` and, off KOR,
//! accrue output VAT out of the VAT-inclusive amount; cost lines on accounts listed in
//! `RulesTuning::input_vat_bp` accrue input VAT (reclaimed) off KOR.

use crate::money::ratio;
use sim_core::domain::rules::{RulesEvent, RulesTuning, VatRegime};
use sim_core::{Account, Cents, Ctx, Date, Day, SimEventKind, World};

/// VAT contained in a VAT-inclusive `amount` at `bp` (e.g. €121 at 2100 bp → €21).
pub fn vat_included(amount: Cents, bp: i64) -> Cents {
    ratio(amount, bp, 10_000 + bp)
}

/// Output VAT in a revenue line: rooms at the room rate, with the breakfast share of
/// `RoomRevenue` and `Refunds` at the breakfast rate.
pub fn output_vat(account: Account, amount: Cents, t: &RulesTuning) -> Cents {
    let (room_bp, bfast_bp) = t.vat_bp;
    match account {
        Account::RoomRevenue | Account::Refunds => {
            let bfast = amount.mul_bp(t.breakfast_share_bp);
            vat_included(amount - bfast, room_bp) + vat_included(bfast, bfast_bp)
        }
        _ => vat_included(amount, room_bp),
    }
}

/// True for ledger accounts that count as turnover (KOR test) and carry output VAT.
pub fn is_revenue(account: Account) -> bool {
    matches!(
        account,
        Account::RoomRevenue | Account::Extras | Account::Refunds
    )
}

/// Read ledger lines posted since the last call: update year-to-date turnover, warn at the
/// KOR warning level, end KOR on the line that reaches the threshold (that line already
/// carries VAT), and accrue output and input VAT while off KOR.
pub fn scan_ledger(world: &mut World, ctx: &mut Ctx) {
    let t = &ctx.tuning.rules;
    let (threshold, warn_at) = t.kor;
    let entries = world.finance.ledger.entries();
    let start = (world.rules.ledger_cursor as usize).min(entries.len());
    let rules = &mut world.rules;
    let mut events = Vec::new();
    for e in &entries[start..] {
        if is_revenue(e.account) {
            rules.turnover_ytd += e.amount;
            if !rules.kor_warned && rules.turnover_ytd >= warn_at {
                rules.kor_warned = true;
                events.push(RulesEvent::KorWarning);
            }
            if rules.vat == VatRegime::Kor && rules.turnover_ytd >= threshold {
                rules.vat = VatRegime::Standard { since: e.day };
                events.push(RulesEvent::KorEnded);
            }
            if rules.vat != VatRegime::Kor {
                rules.vat_due += output_vat(e.account, e.amount, t);
            }
        } else if let VatRegime::Standard { since } = rules.vat
            && e.day >= since
            && let Some(&(_, bp)) = t.input_vat_bp.iter().find(|(a, _)| *a == e.account)
        {
            // Costs are negative lines, so this lowers the VAT due.
            rules.vat_due += vat_included(e.amount, bp);
        }
    }
    rules.ledger_cursor = entries.len() as u64;
    for ev in events {
        ctx.emit(SimEventKind::Rules(ev));
    }
}

/// Quarterly return: pay (or reclaim) the VAT balance and pay on the tourist tax collected.
pub fn file_quarter(world: &mut World, ctx: &mut Ctx) {
    scan_ledger(world, ctx);
    let vat = std::mem::take(&mut world.rules.vat_due);
    let tourist_tax = std::mem::take(&mut world.rules.tourist_tax_due);
    if vat != Cents::ZERO {
        world.post(Account::Vat, -vat, "quarterly VAT return");
    }
    if tourist_tax != Cents::ZERO {
        world.post(Account::TouristTaxPaid, -tourist_tax, "tourist tax return");
    }
    if vat != Cents::ZERO || tourist_tax != Cents::ZERO {
        ctx.emit(SimEventKind::Rules(RulesEvent::QuarterFiled {
            tourist_tax,
            vat: -vat,
        }));
    }
}

/// Inputs to the yearly income tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxYear {
    /// Business profit before income tax.
    pub profit: Cents,
    /// Host passed the hours test for the self-employed deduction.
    pub self_employed: bool,
    /// Starter deduction applies.
    pub starter: bool,
}

/// Yearly income tax and health contribution (GDD "Income tax"):
/// taxable = (1 − MKB) · (profit − self-employed − starter); tax = max(0, brackets − credit)
/// + health · taxable. No tax on a loss.
pub fn income_tax(y: TaxYear, t: &RulesTuning) -> Cents {
    let mut base = y.profit;
    if y.self_employed {
        base -= t.self_employed_deduction.0;
    }
    if y.starter {
        base -= t.starter_deduction;
    }
    if base <= Cents::ZERO {
        return Cents::ZERO;
    }
    let taxable = base - base.mul_bp(t.mkb_bp);
    let mut bracket_tax = Cents::ZERO;
    let mut lower = Cents::ZERO;
    for &(upper, bp) in &t.income_brackets {
        if taxable <= lower {
            break;
        }
        bracket_tax += (taxable.min(upper) - lower).mul_bp(bp);
        lower = upper;
    }
    let after_credit = (bracket_tax - t.general_credit).max(Cents::ZERO);
    after_credit + taxable.mul_bp(t.health_bp)
}

/// Year end: settle income tax on the year's business profit, reset the host's yearly hours
/// (RUL-2 owns this reset; Household runs earlier in the hook order), reset the KOR test,
/// and return to KOR for next year when this year's turnover stayed under the threshold.
pub fn settle_year(world: &mut World, ctx: &mut Ctx) {
    scan_ledger(world, ctx);
    let t = &ctx.tuning.rules;
    let date = world.date();
    let from = world
        .clock
        .day_of(Date::new(date.year, 1, 1))
        .unwrap_or(Day(0));
    // Fines are not deductible; `Other` income is taxable (see `Account::is_taxable`).
    let profit = world.finance.ledger.taxable_profit(from, world.today());
    let hours = world.household.host.as_ref().map_or(0.0, |h| h.hours_year);
    let year_index = (date.year - world.config.start.year).max(0) as u32;
    let tax = income_tax(
        TaxYear {
            profit,
            self_employed: hours >= t.self_employed_deduction.1,
            starter: year_index < t.starter_years,
        },
        t,
    );
    if tax != Cents::ZERO {
        world.post(
            Account::IncomeTax,
            -tax,
            format!("income tax {}", date.year),
        );
    }
    ctx.emit(SimEventKind::Rules(RulesEvent::IncomeTaxSettled(tax)));
    if let Some(host) = world.household.host.as_mut() {
        host.hours_year = 0.0;
    }
    let rules = &mut world.rules;
    if rules.vat != VatRegime::Kor && rules.turnover_ytd < t.kor.0 && rules.vat_due == Cents::ZERO {
        rules.vat = VatRegime::Kor;
    }
    rules.turnover_ytd = Cents::ZERO;
    rules.kor_warned = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use sim_core::Tuning;
    use sim_core::domain::guests::Channel;

    #[test]
    fn vat_included_in_gross_amounts() {
        assert_eq!(vat_included(Cents::euros(121), 2100), Cents::euros(21));
        assert_eq!(vat_included(Cents::euros(109), 900), Cents::euros(9));
        assert_eq!(vat_included(Cents::euros(-121), 2100), Cents::euros(-21));
        let t = RulesTuning::default();
        // €115 night: €103.50 room part at 21% (€17.96) + €11.50 breakfast at 9% (€0.95).
        assert_eq!(
            output_vat(Account::RoomRevenue, Cents::euros(115), &t),
            Cents(1796 + 95)
        );
        assert_eq!(
            output_vat(Account::Extras, Cents::euros(121), &t),
            Cents::euros(21)
        );
    }

    /// GDD worked example: €12,620 profit, year one (starter), under 1,225 hours.
    /// Hand calculation:
    ///   base     = 12,620.00 − 2,123.00            = 10,497.00
    ///   MKB      = 10,497.00 × 12.7%               =  1,333.12 (1,333.119)
    ///   taxable  = 10,497.00 − 1,333.12            =  9,163.88
    ///   brackets = 9,163.88 × 35.75%               =  3,276.09 (3,276.087)
    ///   − credit 1,500.00                          =  1,776.09
    ///   health   = 9,163.88 × 4.85%                =    444.45 (444.448)
    ///   total                                      =  2,220.54
    #[test]
    fn income_tax_on_12620_profit_by_hand() {
        let t = RulesTuning::default();
        let y = TaxYear {
            profit: Cents::euros(12_620),
            self_employed: false,
            starter: true,
        };
        assert_eq!(income_tax(y, &t), Cents(222_054));
        // Year two, no starter: base 12,620 → taxable 11,017.26; brackets 3,938.67;
        // − 1,500 = 2,438.67; health 534.34; total 2,973.01.
        let y2 = TaxYear {
            starter: false,
            ..y
        };
        assert_eq!(income_tax(y2, &t), Cents(297_301));
        // With the self-employed deduction (≥ 1,225 h): base 11,420 → taxable 9,969.66;
        // brackets 3,564.15; − 1,500 = 2,064.15; health 483.53; total 2,547.68.
        let y3 = TaxYear {
            self_employed: true,
            ..y2
        };
        assert_eq!(income_tax(y3, &t), Cents(254_768));
    }

    #[test]
    fn income_tax_brackets_and_losses() {
        let t = RulesTuning::default();
        let at = |profit| {
            income_tax(
                TaxYear {
                    profit,
                    self_employed: false,
                    starter: false,
                },
                &t,
            )
        };
        assert_eq!(at(Cents::euros(-5000)), Cents::ZERO);
        assert_eq!(at(Cents::ZERO), Cents::ZERO);
        // Tiny profit: bracket tax under the credit, only health contribution remains.
        assert_eq!(at(Cents::euros(1000)), Cents::euros(873).mul_bp(485));
        // €100,000 profit → taxable €87,300 spans all three brackets.
        let taxable = Cents::euros(87_300);
        let b = Cents::euros(38_883).mul_bp(3575)
            + Cents::euros(78_426 - 38_883).mul_bp(3756)
            + Cents::euros(87_300 - 78_426).mul_bp(4950);
        assert_eq!(
            at(Cents::euros(100_000)),
            b - Cents::euros(1500) + taxable.mul_bp(485)
        );
    }

    #[test]
    fn kor_warns_then_ends_on_the_crossing_night() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        w.clock.now = Day(100).start();
        w.post(Account::RoomRevenue, Cents::euros(15_999), "x");
        w.post(Account::Breakfast, Cents::euros(-109), "x");
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        scan_ledger(&mut w, &mut ctx);
        assert!(!w.rules.kor_warned);
        w.post(Account::RoomRevenue, Cents::euros(1), "x");
        scan_ledger(&mut w, &mut ctx);
        assert!(w.rules.kor_warned);
        assert_eq!(w.rules.vat, VatRegime::Kor);
        assert_eq!(w.rules.vat_due, Cents::ZERO);
        w.clock.now = Day(200).start();
        w.post(Account::RoomRevenue, Cents::euros(3999), "x");
        scan_ledger(&mut w, &mut ctx);
        assert_eq!(w.rules.vat, VatRegime::Kor);
        // The €115 night that crosses €20,000 is taxed; later lines too; costs reclaim VAT.
        w.post(Account::RoomRevenue, Cents::euros(115), "x");
        w.post(Account::Extras, Cents::euros(121), "x");
        w.post(Account::Breakfast, Cents::euros(-109), "x");
        w.post(Account::Staff, Cents::euros(-50), "x");
        scan_ledger(&mut w, &mut ctx);
        assert_eq!(w.rules.vat, VatRegime::Standard { since: Day(200) });
        assert_eq!(w.rules.vat_due, Cents(1796 + 95 + 2100 - 900));
        let kinds: Vec<_> = ev.iter().map(|e| e.kind.clone()).collect();
        assert_eq!(
            kinds,
            vec![
                SimEventKind::Rules(RulesEvent::KorWarning),
                SimEventKind::Rules(RulesEvent::KorEnded)
            ]
        );
    }

    #[test]
    fn quarter_return_pays_vat_and_tourist_tax() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.rules.vat = VatRegime::Standard { since: Day(0) };
        let id = add_booking(
            &mut w,
            Day(10),
            vec![Cents::euros(121)],
            2,
            Channel::HostNetwork,
        );
        let _ = id;
        let mut ev = Vec::new();
        w.clock.now = Day(10).start();
        {
            let ctx = Ctx::new(&t, w.now(), &mut ev);
            crate::money::post_nightly(&mut w, &ctx, Day(10));
        }
        w.clock.now = Day(89).start(); // 31 March
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        file_quarter(&mut w, &mut ctx);
        let vat = output_vat(Account::RoomRevenue, Cents::euros(121), &t.rules)
            + vat_included(-Cents::euros(6), 2100);
        assert_eq!(sum(&w, Account::Vat), -vat);
        assert_eq!(sum(&w, Account::TouristTaxPaid), Cents(-678));
        assert_eq!(w.rules.vat_due, Cents::ZERO);
        assert_eq!(w.rules.tourist_tax_due, Cents::ZERO);
        assert!(
            ev.iter()
                .any(|e| matches!(e.kind, SimEventKind::Rules(RulesEvent::QuarterFiled { .. })))
        );
        // Nothing to file on KOR without guests: no lines, no event.
        let mut w = world(&t);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, Day(89).start(), &mut ev);
        file_quarter(&mut w, &mut ctx);
        assert!(w.finance.ledger.entries().is_empty() && ev.is_empty());
    }

    #[test]
    fn year_end_taxes_profit_resets_hours_and_kor() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().hours_year = 1300.0;
        w.clock.now = Day(150).start();
        w.post(Account::RoomRevenue, Cents::euros(14_000), "x");
        w.post(Account::Breakfast, Cents::euros(-1380), "x");
        w.post(Account::PartnerIncome, Cents::euros(37_200), "not business");
        // A fine is not deductible; `Other` business income is taxable.
        w.post(Account::Fines, Cents::euros(-1500), "fine");
        w.post(Account::Other, Cents::euros(200), "windfall");
        w.rules.vat = VatRegime::Standard { since: Day(0) }; // left KOR last year
        w.clock.now = Day(364).start(); // 31 Dec 2027
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        file_quarter(&mut w, &mut ctx);
        settle_year(&mut w, &mut ctx);
        let profit = w.finance.ledger.taxable_profit(Day(0), Day(364));
        let input_vat = sum(&w, Account::Vat); // reclaimed breakfast VAT, a business line
        assert_eq!(
            profit,
            Cents::euros(14_000 - 1380 + 200) + input_vat,
            "fine left out"
        );
        let want = income_tax(
            TaxYear {
                profit,
                self_employed: true,
                starter: true,
            },
            &t.rules,
        );
        assert!(want > Cents::ZERO);
        assert_eq!(sum(&w, Account::IncomeTax), -want);
        assert_eq!(w.household.host.as_ref().unwrap().hours_year, 0.0);
        assert_eq!(w.rules.turnover_ytd, Cents::ZERO);
        assert_eq!(w.rules.vat, VatRegime::Kor, "under €20,000: back on KOR");
        // Year two (2028) has no starter deduction.
        w.clock.now = Day(365 + 365).start(); // 31 Dec 2028
        w.post(Account::RoomRevenue, Cents::euros(10_000), "x");
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        settle_year(&mut w, &mut ctx);
        let want2 = income_tax(
            TaxYear {
                profit: Cents::euros(10_000),
                self_employed: false,
                starter: false,
            },
            &t.rules,
        );
        assert_eq!(sum(&w, Account::IncomeTax), -want - want2);
    }
}
