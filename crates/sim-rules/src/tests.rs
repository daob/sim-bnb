//! Whole-year checks: the GDD benchmark years (KOR and off KOR) and money conservation.

use crate::tax::is_revenue;
use crate::testkit::*;
use proptest::prelude::*;
use sim_core::domain::guests::{BookingStatus, Channel};
use sim_core::domain::house::RoomRole;
use sim_core::domain::rules::{RulesCommand, RulesEvent, VatRegime};
use sim_core::{
    Account, Cents, CommandOutcome, Ctx, Day, PlayerCommand, SimEventKind, Subsystem, Tuning, World,
};

/// One benchmark year: `stays` stays of 3 nights at €115 for 2 guests via platform A,
/// arriving every `gap` days from day 1; €10 extras on the first `extras` stays. Breakfast
/// (2 × €6), toiletries (2 × €2.50) and laundry (€9 per turnover) are posted as Ops would.
fn benchmark_year(
    stays: u32,
    gap: u32,
    extras: u32,
    regime: VatRegime,
) -> (World, Vec<RulesEvent>) {
    let t = Tuning::default();
    let mut w = world(&t);
    w.house.rooms[0].role = RoomRole::Guest;
    w.rules.vat = regime;
    for k in 0..stays {
        let id = add_booking(
            &mut w,
            Day(1 + gap * k),
            vec![Cents::euros(115); 3],
            2,
            Channel::PlatformA,
        );
        if k < extras {
            w.demand.bookings.get_mut(&id).unwrap().extras = Cents::euros(10);
        }
    }
    let mut ev = Vec::new();
    for _ in 0..365 {
        run_day(&mut w, &t, &mut ev, |w| {
            let today = w.today();
            let guests = w.demand.guests_on(today) as i64;
            if guests > 0 {
                w.post(Account::Breakfast, Cents::euros(-6) * guests, "breakfast");
                w.post(Account::Toiletries, Cents(-250) * guests, "toiletries");
            }
            let turnovers = w
                .demand
                .bookings
                .values()
                .filter(|b| b.departure() == today)
                .count() as i64;
            if turnovers > 0 {
                w.post(Account::Laundry, Cents::euros(-9) * turnovers, "laundry");
            }
        });
    }
    let rules = ev
        .into_iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Rules(r) => Some(r),
            _ => None,
        })
        .collect();
    (w, rules)
}

fn year_sums(w: &World) -> (Cents, Cents, Cents) {
    let turnover = sum(w, Account::RoomRevenue) + sum(w, Account::Extras);
    let profit = w.finance.ledger.business_profit(Day(0), Day(364));
    (turnover, -sum(w, Account::Vat), profit)
}

/// GDD "Balance targets", column 1: 168 nights at €115 + extras stays on KOR.
#[test]
fn benchmark_on_kor_has_no_vat() {
    let (w, ev) = benchmark_year(56, 6, 50, VatRegime::Kor);
    let (turnover, vat, profit) = year_sums(&w);
    println!("on KOR: turnover {turnover}, net VAT {vat}, profit {profit}");
    assert_eq!(turnover, Cents::euros(19_820));
    assert!(
        !w.finance
            .ledger
            .entries()
            .iter()
            .any(|e| e.account == Account::Vat)
    );
    assert!(ev.contains(&RulesEvent::KorWarning));
    assert!(!ev.contains(&RulesEvent::KorEnded));
    assert_eq!(w.rules.vat, VatRegime::Kor);
    // Tourist tax is collected and paid on in full: 168 nights × 2 guests × €3.39.
    assert_eq!(sum(&w, Account::TouristTaxCollected), Cents(168 * 2 * 339));
    assert_eq!(sum(&w, Account::TouristTaxPaid), -Cents(168 * 2 * 339));
    assert!(
        ev.iter()
            .any(|e| matches!(e, RulesEvent::IncomeTaxSettled(t) if *t > Cents::ZERO))
    );
}

/// GDD "Balance targets", column 2: 201 nights off KOR → net VAT ≈ €3,250 (±10%).
#[test]
fn benchmark_off_kor_net_vat() {
    let (w, ev) = benchmark_year(67, 5, 60, VatRegime::Standard { since: Day(0) });
    let (turnover, vat, profit) = year_sums(&w);
    println!("off KOR all year: turnover {turnover}, net VAT {vat}, profit {profit}");
    assert_eq!(turnover, Cents::euros(23_715));
    assert!(
        (Cents::euros(2925)..=Cents::euros(3575)).contains(&vat),
        "net VAT {vat}"
    );
    assert_eq!(w.rules.vat_due, Cents::ZERO);
    // Four returns filed; still off KOR next year (turnover was over the line).
    let filed = ev
        .iter()
        .filter(|e| matches!(e, RulesEvent::QuarterFiled { .. }))
        .count();
    assert_eq!(filed, 4);
    assert!(matches!(w.rules.vat, VatRegime::Standard { .. }));
}

/// The same 201 nights starting on KOR: KOR ends on the crossing night, VAT only after.
#[test]
fn benchmark_crossing_mid_year() {
    let (w, ev) = benchmark_year(67, 5, 60, VatRegime::Kor);
    let (turnover, vat, profit) = year_sums(&w);
    println!("KOR ends mid-year: turnover {turnover}, net VAT {vat}, profit {profit}");
    assert!(ev.contains(&RulesEvent::KorEnded));
    let VatRegime::Standard { since } = w.rules.vat else {
        panic!("still on KOR");
    };
    let before: Cents = w
        .finance
        .ledger
        .entries()
        .iter()
        .filter(|e| is_revenue(e.account) && e.day < since)
        .map(|e| e.amount)
        .sum();
    assert!(before < Cents::euros(20_000));
    assert!(
        vat > Cents::ZERO && vat < Cents::euros(1000),
        "net VAT {vat}"
    );
}

#[test]
fn take_loan_command_is_handled() {
    let t = Tuning::default();
    let mut w = world(&t);
    let mut ev = Vec::new();
    let mut ctx = Ctx::new(&t, w.now(), &mut ev);
    let cmd = PlayerCommand::Rules(RulesCommand::TakeLoan(Cents::euros(1000)));
    assert_eq!(
        crate::RulesSystem.handle_command(&mut w, &cmd, &mut ctx),
        CommandOutcome::Applied
    );
    let permit = PlayerCommand::Rules(RulesCommand::ApplyForPermit);
    assert_eq!(
        crate::RulesSystem.handle_command(&mut w, &permit, &mut ctx),
        CommandOutcome::Applied
    );
    let other = PlayerCommand::Household(
        sim_core::domain::household::HouseholdCommand::TakeDayOff(Day(1)),
    );
    assert_eq!(
        crate::RulesSystem.handle_command(&mut w, &other, &mut ctx),
        CommandOutcome::NotHandled
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Money is conserved: cash = opening + every ledger line, the tourist-tax liability
    /// equals collected minus paid, and the scan cursor never runs past the ledger.
    #[test]
    fn money_is_conserved(
        stays in proptest::collection::vec((0u32..200, 1u32..6, 50i64..200, 1u8..5, 0u8..6), 0..40),
        costs in proptest::collection::vec((0u32..200, 1i64..50_000), 0..60),
        loans in proptest::collection::vec((0u32..200, -1000i64..3_000_000), 0..4),
        off_kor in any::<bool>(),
    ) {
        let t = Tuning::default();
        let mut w = world(&t);
        w.house.rooms[0].role = RoomRole::Guest;
        w.demand.card_on_file = true;
        if off_kor {
            w.rules.vat = VatRegime::Standard { since: Day(0) };
        }
        let channels = [Channel::PlatformA, Channel::PlatformB, Channel::OwnWebsite, Channel::HostNetwork];
        for &(arrival, nights, price, party, kind) in &stays {
            let id = add_booking(
                &mut w,
                Day(arrival),
                vec![Cents::euros(price); nights as usize],
                party,
                channels[kind as usize % 4],
            );
            let b = w.demand.bookings.get_mut(&id).unwrap();
            b.status = match kind {
                4 => BookingStatus::Cancelled { late: true },
                5 => BookingStatus::NoShow,
                _ => BookingStatus::CheckedIn,
            };
        }
        let mut ev = Vec::new();
        for _ in 0..400 {
            run_day(&mut w, &t, &mut ev, |w| {
                let today = w.today().0;
                for &(d, c) in &costs {
                    if d == today {
                        w.post(Account::Maintenance, -Cents(c), "repair");
                    }
                }
                for &(d, a) in &loans {
                    if d == today {
                        let mut e2 = Vec::new();
                        let ctx = Ctx::new(&t, w.now(), &mut e2);
                        let _ = crate::money::take_loan(w, &ctx, Cents(a));
                    }
                }
            });
            let entries = w.finance.ledger.entries();
            let total: Cents = entries.iter().map(|e| e.amount).sum();
            prop_assert_eq!(w.cash(), w.finance.ledger.opening + total);
            prop_assert_eq!(
                w.rules.tourist_tax_due,
                sum(&w, Account::TouristTaxCollected) + sum(&w, Account::TouristTaxPaid)
            );
            prop_assert!(w.rules.ledger_cursor as usize <= entries.len());
            prop_assert!(w.finance.loans.iter().all(|l| l.principal > Cents::ZERO));
        }
    }
}

/// Scripted players for the inspection-frequency acceptance check.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Player {
    /// Permit, registration, every compliance item, fire kit, 2-guest stays, talks to
    /// neighbours the day they complain.
    Clean,
    /// No permit or registration, 5-guest platform stays, ignores complaints.
    Careless,
}

/// Inspections over `years` for one seed: a 3-night platform stay arrives every 6 days.
/// Bookings are added on arrival and dropped after departure to keep the run fast.
fn inspections(seed: u64, years: u32, player: Player) -> (u32, World) {
    inspections_from(seed, years, player, 60.0)
}

/// [`inspections`] starting from municipality attitude `m0`.
fn inspections_from(seed: u64, years: u32, player: Player, m0: f64) -> (u32, World) {
    use sim_core::domain::guests::ChannelListing;
    use sim_core::domain::house::Upgrade;
    use sim_core::domain::rules::{ComplianceItem, PermitStatus};
    let t = Tuning::default();
    let mut w = world(&t);
    w.rng = sim_core::rng::RngStreams::new(seed);
    w.house.rooms[0].role = RoomRole::Guest;
    w.rules.municipality = m0;
    w.demand.channels.insert(
        Channel::PlatformA,
        ChannelListing {
            listed: true,
            since: Some(Day(0)),
        },
    );
    if player == Player::Clean {
        w.rules.permit = PermitStatus::Granted { since: Day(0) };
        for item in [
            ComplianceItem::RegistrationNumber,
            ComplianceItem::BusinessSetup,
            ComplianceItem::FoodHygiene,
            ComplianceItem::MusicLicence,
            ComplianceItem::GoodLandlordship,
        ] {
            w.rules.compliance.insert(item);
        }
        w.house.upgrades.insert(Upgrade::FireSafetyKit);
    }
    let party = if player == Player::Clean { 2 } else { 5 };
    let mut ev = Vec::new();
    let mut count = 0;
    for _ in 0..years * 365 {
        run_day(&mut w, &t, &mut ev, |w| {
            let today = w.today();
            w.demand.bookings.retain(|_, b| b.departure() >= today);
            if today.0 % 6 == 1 {
                add_booking(
                    w,
                    today,
                    vec![Cents::euros(115); 3],
                    party,
                    Channel::PlatformA,
                );
            }
            if player == Player::Clean {
                let open: Vec<_> = w
                    .rules
                    .complaints
                    .iter()
                    .filter(|c| c.resolved.is_none())
                    .map(|c| c.id)
                    .collect();
                let mut e2 = Vec::new();
                let mut ctx = Ctx::new(&t, w.now(), &mut e2);
                for id in open {
                    crate::neighbours::talk(w, &mut ctx, id);
                }
            }
        });
        count += ev
            .drain(..)
            .filter(|e| {
                matches!(
                    e.kind,
                    SimEventKind::Rules(RulesEvent::InspectionDone { .. })
                )
            })
            .count() as u32;
    }
    (count, w)
}

/// Mean years between inspections over `seeds` seeds of `years` years each.
fn years_per_inspection(seeds: u64, years: u32, player: Player) -> f64 {
    let total: u32 = (1..=seeds).map(|s| inspections(s, years, player).0).sum();
    (seeds as f64 * years as f64) / total.max(1) as f64
}

/// RUL-1 acceptance: a clean player sees ~1 inspection per 4–5 years over 500 seeds; a
/// careless one several a year.
#[test]
fn inspection_frequency_clean_vs_careless() {
    let clean = years_per_inspection(500, 5, Player::Clean);
    let careless = 1.0 / years_per_inspection(500, 5, Player::Careless);
    println!("clean: one inspection per {clean:.2} years; careless: {careless:.2} per year");
    assert!((4.0..=5.6).contains(&clean), "clean {clean}");
    assert!(careless >= 2.0, "careless {careless}");
}

/// A careless run racks up serious no-permit violations: with no permit to withdraw, the
/// refusal keeps being extended, and every unpermitted stay is flagged.
#[test]
fn careless_player_is_flagged_fined_and_refused() {
    use sim_core::domain::rules::PermitStatus;
    let (n, w) = inspections(7, 4, Player::Careless);
    assert!(n >= 3, "{n} inspections");
    assert!(w.rules.serious_violations() >= 3);
    assert!(
        matches!(w.rules.permit, PermitStatus::Refused { until } if until > w.today()),
        "{:?}",
        w.rules.permit
    );
    assert!(!w.rules.unpermitted.is_empty());
    assert!(!w.demand.channels[&Channel::PlatformA].listed, "delisted");
    assert!(sum(&w, Account::Fines) < Cents::euros(-10_000));
}

/// A player who cleans up after a bad patch (attitude 10) recovers: no new violations,
/// attitude back near 60, and inspections slow down again in the third year.
#[test]
fn a_player_who_cleans_up_recovers() {
    let seeds = 50;
    let mut late = 0;
    for seed in 1..=seeds {
        let (_, w) = inspections_from(seed, 3, Player::Clean, 10.0);
        assert!(w.rules.violations.is_empty());
        assert!(w.rules.municipality >= 50.0, "M {}", w.rules.municipality);
        late += w.rules.last_inspection.is_some_and(|d| d.0 >= 2 * 365) as u32;
    }
    // Year three's odds are back near the clean 0.004/week (≈19% a year): well under half.
    assert!(
        late < seeds as u32 / 2,
        "{late} of {seeds} inspected in year three"
    );
}
