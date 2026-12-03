//! Money panel: cash and overdraft, this month's lines by account, the KOR meter, taxes due
//! and loans (GDD "Economy"). Read-only: money moves through other panels' commands.

use super::common::{self, BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use sim_core::domain::rules::VatRegime;
use sim_core::{Account, Cents, Day, Ledger};
use std::collections::BTreeMap;

/// Sum of each account over the inclusive day range, in account order.
pub fn lines_by_account(ledger: &Ledger, from: Day, to: Day) -> BTreeMap<Account, Cents> {
    let mut out = BTreeMap::new();
    for e in ledger.entries() {
        if e.day >= from && e.day <= to {
            *out.entry(e.account).or_insert(Cents::ZERO) += e.amount;
        }
    }
    out
}

/// Draw the panel.
pub fn show(ui: &mut egui::Ui, game: &GameState) {
    let w = game.engine.world();
    let tuning = game.engine.tuning();
    let f = &tuning.finance;
    let cash = w.cash();

    ui.heading("Cash");
    ui.horizontal(|ui| {
        let color = if cash < Cents::ZERO { BAD } else { GOOD };
        ui.colored_label(color, egui::RichText::new(cash.to_string()).size(20.0));
        ui.weak(format!("overdraft down to {}", f.overdraft_limit));
        if w.finance.overdrawn_days > 0 {
            ui.colored_label(
                WARN,
                format!(
                    "overdrawn {} days (bank meeting at {})",
                    w.finance.overdrawn_days, f.bank_meeting_days
                ),
            );
        }
    });

    // This month so far.
    let date = w.date();
    let today = w.today();
    let first = Day(today.0.saturating_sub(date.day - 1));
    let lines = lines_by_account(&w.finance.ledger, first, today);
    ui.add_space(8.0);
    ui.heading(format!("This month ({}-{:02})", date.year, date.month));
    if lines.is_empty() {
        ui.weak("Nothing posted yet this month.");
    } else {
        egui::Grid::new("month")
            .striped(true)
            .num_columns(2)
            .spacing([24.0, 4.0])
            .show(ui, |ui| {
                for (acc, amount) in &lines {
                    ui.label(labels::account(*acc));
                    let color = if *amount >= Cents::ZERO { GOOD } else { BAD };
                    ui.colored_label(color, amount.to_string());
                    ui.end_row();
                }
                let business: Cents = lines
                    .iter()
                    .filter(|(a, _)| a.is_business())
                    .map(|(_, c)| *c)
                    .sum();
                let all: Cents = lines.values().copied().sum();
                ui.strong("B&B result");
                ui.strong(business.to_string());
                ui.end_row();
                ui.strong("Household net");
                ui.strong(all.to_string());
                ui.end_row();
            });
    }

    // KOR meter (GDD "VAT and the KOR cliff").
    ui.add_space(8.0);
    ui.heading("Turnover and KOR");
    let (line, warn) = tuning.rules.kor;
    let ytd = w.rules.turnover_ytd;
    match w.rules.vat {
        VatRegime::Kor => {
            let color = if ytd >= warn { WARN } else { GOOD };
            let frac = if line.0 > 0 {
                ytd.0 as f64 / line.0 as f64
            } else {
                1.0
            };
            common::meter(ui, frac, format!("{ytd} / {line} this year"), color);
            ui.weak(format!(
                "On KOR: no VAT. Warning at {warn}; the booking that crosses {line} ends KOR."
            ));
        }
        VatRegime::Standard { since } => {
            common::meter(ui, 1.0, format!("{ytd} this year"), BAD);
            ui.colored_label(
                BAD,
                format!(
                    "Off KOR since {}: prices include VAT; VAT due this quarter {}",
                    w.clock.date_of(since),
                    w.rules.vat_due
                ),
            );
        }
    }
    ui.label(format!(
        "Tourist tax collected, not yet paid: {}",
        w.rules.tourist_tax_due
    ));

    if !w.finance.loans.is_empty() {
        ui.add_space(8.0);
        ui.heading("Loans");
        for l in &w.finance.loans {
            ui.label(format!(
                "{} at {:.1}%, {} a month",
                l.principal,
                l.rate_bp as f64 / 100.0,
                l.monthly
            ));
        }
    }

    ui.add_space(8.0);
    ui.heading("Recent lines");
    egui::Grid::new("recent")
        .striped(true)
        .num_columns(4)
        .spacing([16.0, 2.0])
        .show(ui, |ui| {
            for e in w.finance.ledger.entries().iter().rev().take(12) {
                ui.weak(w.clock.date_of(e.day).to_string());
                ui.label(labels::account(e.account));
                ui.label(&e.memo);
                let color = if e.amount >= Cents::ZERO { GOOD } else { BAD };
                ui.colored_label(color, e.amount.to_string());
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_lines_sum_per_account_in_range() {
        let mut l = Ledger::new(Cents::euros(100));
        l.post(Day(0), Account::RoomRevenue, Cents::euros(90), "old");
        l.post(Day(5), Account::RoomRevenue, Cents::euros(100), "a");
        l.post(Day(6), Account::RoomRevenue, Cents::euros(110), "b");
        l.post(Day(6), Account::PlatformFees, Cents::euros(-30), "fee");
        let m = lines_by_account(&l, Day(5), Day(6));
        assert_eq!(m[&Account::RoomRevenue], Cents::euros(210));
        assert_eq!(m[&Account::PlatformFees], Cents::euros(-30));
        assert_eq!(m.len(), 2);
    }
}
