use super::*;
use crate::Engine;
use proptest::prelude::*;
use sim_core::domain::house::{RoomRole, Tier};
use sim_core::domain::household::MemberRole;
use sim_core::domain::rules::{Rule, Violation};
use sim_core::{NewGameConfig, SimEvent, Tuning};

/// A set-up world (household, house) from the full engine, before any tick ran.
fn world() -> (World, Tuning) {
    let e = Engine::new_game(NewGameConfig::default(), Tuning::default());
    (e.world().clone(), e.tuning().clone())
}

fn set_day(w: &mut World, day: u32) {
    w.clock.now = Day(day).start();
}

/// Run progression's day end for `day` and return its events.
fn day_end(w: &mut World, t: &Tuning, day: u32) -> Vec<ProgressEvent> {
    set_day(w, day);
    let mut ev: Vec<SimEvent> = Vec::new();
    let mut ctx = Ctx::new(t, w.now(), &mut ev);
    ProgressSystem.on_day_end(w, &mut ctx);
    progress_events(ev)
}

fn month_end(w: &mut World, t: &Tuning) -> Vec<ProgressEvent> {
    let mut ev: Vec<SimEvent> = Vec::new();
    let mut ctx = Ctx::new(t, w.now(), &mut ev);
    ProgressSystem.on_month_end(w, &mut ctx);
    progress_events(ev)
}

fn progress_events(ev: Vec<SimEvent>) -> Vec<ProgressEvent> {
    ev.into_iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Progress(p) => Some(p),
            _ => None,
        })
        .collect()
}

fn set_harmony(w: &mut World, h: f64) {
    for m in &mut w.household.members {
        m.harmony = h;
    }
}

fn violation(day: u32, serious: bool) -> Violation {
    Violation {
        rule: Rule::NoResident,
        day: Day(day),
        fine: Cents::euros(3000),
        serious,
    }
}

fn furnish_rooms(w: &mut World, n: usize) {
    for r in w.house.rooms.iter_mut().take(n) {
        r.role = RoomRole::Guest;
        r.bed_tier = Some(Tier::Good);
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

// --- Life score ---------------------------------------------------------------------

#[test]
fn new_game_starts_level_with_the_baseline() {
    let (w, _) = world();
    let l = &w.progress.life;
    assert!(near(l.money, 50.0), "{l:?}");
    assert!(near(l.family, 70.0));
    assert!(near(l.reputation, 0.0), "no reviews, no reputation yet");
    assert!(near(l.compliance, 100.0));
    assert!(near(l.community, 65.0), "goodwill 70, attitude 60");
    assert!(near(
        w.progress.life_score(),
        15.0 + 21.0 + 0.0 + 6.5 + 10.0
    ));
    assert_eq!(w.progress.goals.len(), 4);
}

#[test]
fn money_tracks_net_worth_against_the_no_bnb_household() {
    let (mut w, t) = world();
    w.post(Account::RoomRevenue, Cents::euros(10_000), "test");
    day_end(&mut w, &t, 0);
    assert!(near(w.progress.life.money, 75.0));
    // Half of capital spend stays in the house: €4,000 of furnishing costs €2,000.
    w.post(Account::Upgrades, Cents::euros(-4000), "furnish");
    day_end(&mut w, &t, 1);
    assert!(near(w.progress.life.money, 70.0));
    // A loan adds cash and debt: no change.
    w.post(Account::Loan, Cents::euros(5000), "loan");
    w.finance.loans.push(sim_core::domain::finance::Loan {
        principal: Cents::euros(5000),
        rate_bp: 700,
        monthly: Cents::euros(100),
        since: Day(2),
    });
    day_end(&mut w, &t, 2);
    assert!(near(w.progress.life.money, 70.0));
}

#[test]
fn month_end_moves_the_baseline_with_household_lines() {
    let (mut w, t) = world();
    let h = &t.household;
    w.post(
        Account::PartnerIncome,
        Cents(h.partner_income_month),
        "salary",
    );
    w.post(
        Account::HouseholdCosts,
        -Cents(h.household_costs_month),
        "costs",
    );
    month_end(&mut w, &t);
    assert_eq!(w.progress.months, 1);
    assert!(near(w.progress.life.money, 50.0));
}

#[test]
fn reputation_needs_reviews_behind_the_rating() {
    let (mut w, t) = world();
    w.stay.rating = 9.5;
    w.stay.review_count = 5;
    day_end(&mut w, &t, 0);
    assert!(near(w.progress.life.reputation, 0.8 * 100.0 * 0.5));
    w.stay.review_count = 40;
    w.progress.repeat_guests = 5;
    day_end(&mut w, &t, 1);
    assert!(near(w.progress.life.reputation, 100.0));
}

#[test]
fn compliance_penalties_fade_over_two_years() {
    let (mut w, t) = world();
    w.rules.violations.push(violation(0, true));
    day_end(&mut w, &t, 0);
    assert!(near(w.progress.life.compliance, 60.0));
    day_end(&mut w, &t, 365);
    assert!(near(w.progress.life.compliance, 80.0));
    w.rules.violations.push(violation(365, false));
    w.rules.permit = PermitStatus::Withdrawn { since: Day(365) };
    day_end(&mut w, &t, 365);
    assert!(near(w.progress.life.compliance, 100.0 - 20.0 - 15.0 - 50.0));
    day_end(&mut w, &t, 2000);
    assert!(near(w.progress.life.compliance, 50.0));
}

// --- Fail states --------------------------------------------------------------------

#[test]
fn family_crisis_is_warned_then_closes_after_two_weeks() {
    let (mut w, t) = world();
    set_harmony(&mut w, 20.0);
    let ev = day_end(&mut w, &t, 10);
    assert!(ev.contains(&ProgressEvent::Warning {
        fail: FailState::FamilyClosed,
        earliest: Day(24),
    }));
    assert!(
        matches!(&w.narration.pending.last().unwrap().card, NarrationCard::Letter { from, .. } if from == "family"),
        "a warning letter"
    );
    set_harmony(&mut w, 5.0);
    for d in 11..30 {
        w.household.crisis_days = d - 10;
        let ev = day_end(&mut w, &t, d);
        let failed = ev.contains(&ProgressEvent::Failed(FailState::FamilyClosed));
        assert_eq!(failed, d == 24, "day {d}");
        if failed {
            break;
        }
    }
    assert_eq!(w.progress.ended, Some(FailState::FamilyClosed));
    assert!(w.progress.game_over());
    assert!(w.progress.warnings.is_empty());
    // Game over: nothing more happens.
    assert!(day_end(&mut w, &t, 31).is_empty());
}

#[test]
fn a_trigger_without_a_warning_waits_two_weeks() {
    let (mut w, t) = world();
    set_harmony(&mut w, 5.0);
    w.household.crisis_days = 14;
    let ev = day_end(&mut w, &t, 0);
    assert!(matches!(ev[..], [ProgressEvent::Warning { .. }]));
    for d in 1..14 {
        assert!(day_end(&mut w, &t, d).is_empty(), "day {d}");
    }
    let ev = day_end(&mut w, &t, 14);
    assert_eq!(ev, vec![ProgressEvent::Failed(FailState::FamilyClosed)]);
}

#[test]
fn family_warning_lifts_only_with_a_margin() {
    let (mut w, t) = world();
    set_harmony(&mut w, 24.0);
    day_end(&mut w, &t, 0);
    set_harmony(&mut w, 27.0);
    assert!(day_end(&mut w, &t, 1).is_empty());
    set_harmony(&mut w, 31.0);
    assert_eq!(
        day_end(&mut w, &t, 2),
        vec![ProgressEvent::WarningLifted(FailState::FamilyClosed)]
    );
    assert!(w.progress.warnings.is_empty());
}

#[test]
fn two_failed_bank_meetings_bankrupt_the_household() {
    let (mut w, t) = world();
    w.post(Account::Other, Cents::euros(-10_000), "spend");
    w.finance.bank_meetings.push(Day(50));
    let ev = day_end(&mut w, &t, 50);
    assert!(ev.contains(&ProgressEvent::Warning {
        fail: FailState::Bankruptcy,
        earliest: Day(64),
    }));
    assert!(day_end(&mut w, &t, 70).is_empty());
    w.finance.bank_meetings.push(Day(80));
    let ev = day_end(&mut w, &t, 80);
    assert!(ev.contains(&ProgressEvent::Failed(FailState::Bankruptcy)));
    assert_eq!(w.progress.ended, Some(FailState::Bankruptcy));
}

#[test]
fn getting_back_in_the_black_lifts_the_bank_warning() {
    let (mut w, t) = world();
    w.post(Account::Other, Cents::euros(-10_000), "spend");
    w.finance.bank_meetings.push(Day(50));
    day_end(&mut w, &t, 50);
    w.post(Account::Loan, Cents::euros(5000), "loan");
    assert_eq!(
        day_end(&mut w, &t, 51),
        vec![ProgressEvent::WarningLifted(FailState::Bankruptcy)]
    );
    // Meetings older than six months do not count.
    w.post(Account::Other, Cents::euros(-5000), "spend");
    w.finance.bank_meetings.push(Day(240));
    day_end(&mut w, &t, 240);
    let ev = day_end(&mut w, &t, 260);
    assert!(!ev.contains(&ProgressEvent::Failed(FailState::Bankruptcy)));
}

#[test]
fn a_clean_appeal_saves_the_campaign() {
    let (mut w, t) = world();
    w.rules.permit = PermitStatus::Granted { since: Day(0) };
    w.rules.violations.push(violation(100, true));
    w.rules.violations.push(violation(100, true));
    let ev = day_end(&mut w, &t, 100);
    assert!(
        ev.contains(&ProgressEvent::Warning {
            fail: FailState::PermitWithdrawn,
            earliest: Day(114),
        }),
        "two serious violations: one more withdraws the permit"
    );
    w.rules.violations.push(violation(150, true));
    w.rules.permit = PermitStatus::Withdrawn { since: Day(150) };
    let ev = day_end(&mut w, &t, 150);
    assert!(ev.contains(&ProgressEvent::AppealOpened { decision: Day(240) }));
    for d in 151..240 {
        let ev = day_end(&mut w, &t, d);
        assert!(ev.is_empty(), "day {d}: {ev:?}");
    }
    let ev = day_end(&mut w, &t, 240);
    assert_eq!(
        ev,
        vec![
            ProgressEvent::AppealDecided { granted: true },
            ProgressEvent::WarningLifted(FailState::PermitWithdrawn),
        ]
    );
    assert!(!w.progress.game_over());
}

#[test]
fn a_lost_appeal_or_a_second_withdrawal_ends_the_campaign() {
    let (mut w, t) = world();
    w.rules.permit = PermitStatus::Withdrawn { since: Day(10) };
    day_end(&mut w, &t, 10);
    // A violation during the appeal loses it; the warning is old enough to fail at once.
    w.rules.violations.push(violation(30, false));
    let ev = day_end(&mut w, &t, 30);
    assert_eq!(
        ev,
        vec![
            ProgressEvent::AppealDecided { granted: false },
            ProgressEvent::Failed(FailState::PermitWithdrawn),
        ]
    );

    let (mut w, t) = world();
    w.progress.appeal = Some(Appeal {
        withdrawn_since: Day(10),
        decision: Day(100),
        violations_at_open: 0,
        unpermitted_at_open: 0,
        outcome: Some(true),
    });
    w.rules.permit = PermitStatus::Withdrawn { since: Day(300) };
    day_end(&mut w, &t, 300);
    assert!(!day_end(&mut w, &t, 313).contains(&ProgressEvent::Failed(FailState::PermitWithdrawn)));
    assert!(day_end(&mut w, &t, 314).contains(&ProgressEvent::Failed(FailState::PermitWithdrawn)));
}

#[test]
fn two_burnouts_in_six_months_bring_doctors_orders() {
    let (mut w, t) = world();
    let host = w.household.host.as_mut().unwrap();
    host.burnouts.push(Day(20));
    day_end(&mut w, &t, 20);
    w.household.host.as_mut().unwrap().burnouts.push(Day(30));
    assert!(
        day_end(&mut w, &t, 30).is_empty(),
        "warning is only 10 days old"
    );
    let ev = day_end(&mut w, &t, 34);
    assert_eq!(
        ev,
        vec![
            ProgressEvent::Failed(FailState::DoctorsOrders),
            ProgressEvent::DoctorsOrders { until: Day(126) },
        ]
    );
    assert!(!w.progress.game_over(), "not game over");
    assert!(w.progress.closed_on(Day(125)) && !w.progress.closed_on(Day(126)));
    // The punished burnouts do not count again.
    assert!(day_end(&mut w, &t, 35).is_empty());
    assert!(w.progress.warnings.is_empty());
}

// --- Chapters and endings ----------------------------------------------------------

#[test]
fn chapter_one_goals_tick_off_and_the_chapter_ends_after_month_three() {
    let (mut w, t) = world();
    w.rules.permit = PermitStatus::Granted { since: Day(5) };
    furnish_rooms(&mut w, 1);
    let ev = day_end(&mut w, &t, 5);
    assert!(ev.contains(&ProgressEvent::GoalMet(Goal::PermitGranted)));
    assert!(ev.contains(&ProgressEvent::GoalMet(Goal::RoomFurnished)));
    month_end(&mut w, &t);
    month_end(&mut w, &t);
    assert_eq!(w.progress.chapter, Chapter::SpareRoom);
    set_day(&mut w, 89);
    let ev = month_end(&mut w, &t);
    assert!(ev.contains(&ProgressEvent::ChapterEnded {
        chapter: Chapter::SpareRoom,
        met: 2,
        of: 4,
    }));
    assert!(ev.contains(&ProgressEvent::ChapterStarted(Chapter::FirstSeason)));
    assert_eq!(w.progress.chapter_started, Day(90));
    assert_eq!(w.progress.history.len(), 1);
    assert_eq!(w.progress.goals.len(), 3);
}

#[test]
fn end_of_chapter_goals_are_judged_at_the_end() {
    let (mut w, t) = world();
    w.progress.chapter = Chapter::FirstSeason;
    w.progress.chapter_started = Day(90);
    w.progress.goals = goal_list(&t.progress, Chapter::FirstSeason);
    w.progress.months = 8;
    let ev = day_end(&mut w, &t, 200);
    assert!(!ev.contains(&ProgressEvent::GoalMet(Goal::NoBurnout)));
    set_day(&mut w, 272);
    month_end(&mut w, &t);
    let done = &w.progress.history[0];
    assert_eq!(done.goals[2].goal, Goal::NoBurnout);
    assert_eq!(done.goals[2].met, Some(Day(272)));
}

#[test]
fn the_campaign_ends_with_a_profile_ending_and_an_epilogue() {
    let (mut w, t) = world();
    w.progress.chapter = Chapter::HomeThatWorks;
    w.progress.goals = goal_list(&t.progress, Chapter::HomeThatWorks);
    w.progress.months = 35;
    set_day(&mut w, 1094);
    let ev = month_end(&mut w, &t);
    assert!(ev.contains(&ProgressEvent::CampaignEnded(Ending::HouseBack)));
    assert_eq!(w.progress.chapter, Chapter::Finished);
    let mut ev = Vec::new();
    let mut ctx = Ctx::new(&t, w.now(), &mut ev);
    ProgressSystem.on_year_end(&mut w, &mut ctx);
    let card = &w.narration.pending.last().unwrap().card;
    match card {
        NarrationCard::Epilogue {
            year, highlights, ..
        } => {
            assert_eq!(*year, 1);
            assert!(highlights.contains(&"ending_house_back".to_string()));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn endings_follow_the_profile() {
    let (mut w, t) = world();
    let pt = &t.progress;
    furnish_rooms(&mut w, 1);
    w.progress.life = LifeScore {
        money: 80.0,
        family: 40.0,
        reputation: 50.0,
        community: 50.0,
        compliance: 100.0,
    };
    assert_eq!(ending_for(&w, pt), Ending::TirelessEntrepreneur);
    w.progress.life.family = 55.0;
    assert_eq!(ending_for(&w, pt), Ending::HomeThatWorks);
    w.progress.life.money = 50.0;
    w.progress.life.reputation = 80.0;
    assert_eq!(ending_for(&w, pt), Ending::FriendsAllOverTheWorld);
    furnish_rooms(&mut w, 2);
    w.progress.life.family = 70.0;
    assert_eq!(ending_for(&w, pt), Ending::CosyTwoRoom);
}

// --- Property: every fail state is warned at least two weeks ahead ------------------

/// Random daily shocks to every signal a fail state reads.
fn shock(w: &mut World, rng: &mut u64, day: u32) {
    let mut roll = |n: u64| {
        *rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*rng >> 33) % n
    };
    match roll(12) {
        0 => {
            let amount = roll(30_000) as i64 - 15_000;
            w.post(Account::Other, Cents::euros(amount), "shock");
        }
        1 => w.finance.bank_meetings.push(Day(day)),
        2 => {
            if let Some(h) = w.household.host.as_mut() {
                h.burnouts.push(Day(day));
            }
        }
        3 => {
            let h = roll(100) as f64;
            for m in &mut w.household.members {
                if m.role != MemberRole::Host {
                    m.harmony = h;
                }
            }
        }
        4 => w.household.crisis_days = roll(20) as u32,
        5 => w.household.crisis_days = 0,
        6 => w.rules.violations.push(violation(day, roll(2) == 0)),
        7 => {
            w.rules.permit = match roll(3) {
                0 => PermitStatus::Granted { since: Day(day) },
                _ => PermitStatus::Withdrawn { since: Day(day) },
            }
        }
        _ => {}
    }
}

/// Play 400 shocked days and check the warning rule. Returns the fail states reached.
fn run_shocked(seed: u64) -> Result<Vec<FailState>, String> {
    let (mut w, t) = world();
    let mut rng = seed;
    let mut warned: Vec<(FailState, u32)> = Vec::new();
    let mut fails = Vec::new();
    for day in 0..400u32 {
        // About one shock every two days.
        if day % 2 == 0 {
            shock(&mut w, &mut rng, day);
        }
        for e in day_end(&mut w, &t, day) {
            match e {
                ProgressEvent::Warning { fail, earliest } => {
                    if warned.iter().any(|(f, _)| *f == fail) || earliest != Day(day + 14) {
                        return Err(format!("bad warning {fail:?} on day {day}"));
                    }
                    warned.push((fail, day));
                }
                ProgressEvent::WarningLifted(fail) => warned.retain(|(f, _)| *f != fail),
                ProgressEvent::Failed(fail) => {
                    let since = warned.iter().find(|(f, _)| *f == fail).map(|(_, d)| *d);
                    if !since.is_some_and(|s| s + 14 <= day) {
                        return Err(format!("{fail:?} on day {day}, warned {since:?}"));
                    }
                    warned.retain(|(f, _)| *f != fail);
                    fails.push(fail);
                }
                _ => {}
            }
        }
        if w.progress.game_over() {
            break;
        }
        if w.progress.warnings.len() != warned.len()
            || !w
                .progress
                .warnings
                .iter()
                .all(|wn| warned.contains(&(wn.fail, wn.since.0)))
        {
            return Err(format!(
                "state and events disagree on day {day}: {:?} vs {warned:?}",
                w.progress.warnings
            ));
        }
        if !w.progress.life_score().is_finite() {
            return Err("life score not finite".into());
        }
    }
    Ok(fails)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn every_fail_state_is_warned_two_weeks_ahead(seed in any::<u64>()) {
        let r = run_shocked(seed);
        prop_assert!(r.is_ok(), "{:?}", r);
    }
}

#[test]
fn the_shock_test_reaches_every_fail_state() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..200 {
        seen.extend(run_shocked(seed).unwrap());
    }
    assert_eq!(seen.len(), FailState::ALL.len(), "{seen:?}");
}
