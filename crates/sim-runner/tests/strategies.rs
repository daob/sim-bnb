//! The five GDD strategies play the full engine and do what their docs say.

use sim_core::domain::house::Upgrade;
use sim_core::domain::ops::HelpKind;
use sim_core::domain::rules::{ComplianceItem, PermitStatus, Rule};
use sim_core::{Day, Tuning};
use sim_engine::Engine;
use sim_runner::report::{render, run_seed, run_seeds};
use sim_runner::strategies::{Strategy, StrategyBot};
use sim_runner::{DayRow, bots, run};

fn play(name: &str, days: u32) -> (Engine, Vec<DayRow>) {
    let strategy = Strategy::by_name(name).expect("strategy");
    let mut bot = StrategyBot::new(strategy);
    run(1, days, &mut bot, &Tuning::default())
}

#[test]
fn every_strategy_is_found_by_name() {
    for s in Strategy::all() {
        assert!(bots::by_name(s.name).is_some(), "{}", s.name);
        assert!(bots::NAMES.contains(&s.name));
    }
    assert!(bots::by_name("nobody").is_none());
}

#[test]
fn every_strategy_opens_its_rooms_and_sells_nights_only_with_a_permit() {
    for s in Strategy::all() {
        let (engine, rows) = play(s.name, 120);
        let w = engine.world();
        // Every planned room is a furnished guest room by day 120.
        let open = rows.last().map_or(0, |r| r.rooms_open);
        assert_eq!(open as usize, s.rooms.len(), "{}", s.name);
        assert!(
            w.house.guest_rooms().all(|r| r.bed_tier == Some(s.tier)),
            "{}",
            s.name
        );
        // Guests came, and none before the permit (no strategy accepts before it).
        let sold: u32 = rows.iter().map(|r| r.rooms_sold).sum();
        assert!(sold > 0, "{} sold no nights", s.name);
        let PermitStatus::Granted { since } = w.rules.permit else {
            panic!("{}: permit {:?}", s.name, w.rules.permit);
        };
        assert!(
            rows.iter()
                .filter(|r| r.day < since.0)
                .all(|r| r.rooms_sold == 0),
            "{} hosted before the permit",
            s.name
        );
        assert!(w.rules.unpermitted.is_empty(), "{}", s.name);
    }
}

#[test]
fn only_the_rule_breaker_skips_hygiene_and_fire_safety() {
    for s in Strategy::all() {
        let (engine, _) = play(s.name, 3);
        let w = engine.world();
        let legal =
            w.rules.has(ComplianceItem::FoodHygiene) && w.house.has_upgrade(Upgrade::FireSafetyKit);
        assert_eq!(legal, s.name != "rule_breaker", "{}", s.name);
        assert!(
            w.rules.has(ComplianceItem::RegistrationNumber),
            "{}",
            s.name
        );
    }
}

#[test]
fn greedy_borrows_for_an_en_suite_in_spring() {
    let (before, _) = play("greedy", 70);
    assert_eq!(before.world().finance.debt().0, 0);
    let (after, _) = play("greedy", 80);
    let w = after.world();
    assert!(w.finance.debt().0 > 0);
    assert!(w.house.rooms.iter().any(|r| r.key == "attic" && r.en_suite));
    assert!(w.house.guest_rooms().all(|r| r.ac));
    assert!(w.ops.staff.is_empty(), "greedy never hires help");
}

#[test]
fn balanced_hires_a_cleaner_with_the_second_room_in_april() {
    let (march, rows) = play("balanced", 85);
    assert!(march.world().ops.staff.is_empty());
    assert_eq!(rows.last().map(|r| r.rooms_open), Some(1));
    let (april, _) = play("balanced", 95);
    let w = april.world();
    assert_eq!(w.house.guest_rooms().count(), 2);
    assert!(w.ops.staff.iter().any(|s| s.kind == HelpKind::Cleaner));
}

#[test]
fn rule_breaker_plans_family_trips_for_the_year() {
    let (engine, _) = play("rule_breaker", 1);
    let planned = &engine.world().household.planned;
    // Second weekend of each month (24 days) and 14–20 July (7 days).
    assert_eq!(planned.len(), 31);
    assert!(planned.iter().all(|(d, _)| *d > Day(0)));
}

#[test]
fn rule_breaker_trips_with_guests_at_home_are_seen() {
    // The household keeps today's trip listed until after the Rules day-end checks, so a
    // trip with guests in the house and nobody at home is a NoResident breach.
    let (engine, _) = play("rule_breaker", 365);
    let r = &engine.world().rules;
    let seen = r.evidence.get(&Rule::NoResident).copied().unwrap_or(0)
        + r.violations
            .iter()
            .filter(|v| v.rule == Rule::NoResident)
            .count() as u32;
    assert!(
        seen > 0,
        "no NoResident evidence or violation in a year of trips"
    );
}

#[test]
fn cosy_sets_a_two_night_minimum() {
    let (engine, _) = play("cosy", 1);
    let w = engine.world();
    assert!(w.demand.pricing.values().all(|p| p.min_stay == 2));
}

#[test]
fn report_results_do_not_depend_on_threads() {
    let t = Tuning::default();
    let one = run_seeds(&[1, 2, 3], 40, &t, 1);
    let three = run_seeds(&[1, 2, 3], 40, &t, 3);
    assert_eq!(one, three);
    assert_eq!(one.len(), 15);
    assert_eq!(&one[..5], &run_seed(1, 40, &t)[..]);
    assert!(one.windows(2).all(|w| w[0].seed <= w[1].seed));
}

#[test]
fn report_prints_every_gdd_target_row() {
    let years = run_seeds(&[1, 2], 30, &Tuning::default(), 2);
    let text = render(&years, 2, 30);
    for metric in [
        "Year-one occupancy, balanced play",
        "Mature occupancy, good play",
        "Rating, good play / careless play",
        "Payback of a €4,000 room fit-out",
        "Burnout with two rooms and no help, by end of summer",
        "Burnout with two rooms and a cleaner",
        "Rule-breaker: more money in most years",
        "Rule-breaker: Life score at least 10 points lower",
        "Rule-breaker: permit lost",
        "Bankruptcy, balanced play / reckless upgrades in year one",
        "Notable events per game month",
        "Real time per game year at normal speed with skips",
    ] {
        assert!(text.contains(&format!("| {metric} |")), "missing {metric}");
    }
    for s in Strategy::all() {
        assert!(text.contains(&format!("| {} |", s.name)));
    }
}
