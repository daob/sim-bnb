//! Inspections: the weekly roll, announced and unannounced visits, the rule checks, fines
//! with the repeat multiplier, and permit withdrawal on the third serious violation.
//! GDD: "Rules and regulation" (Inspections, Municipality attitude).
//!
//! Weekly odds: `p = 0.004 + 0.01·C_open + 0.03·F_platform + 0.02·max(0, (60 − M) / 60)`,
//! plus a small term while the house is over the area cap (the "risky build" toggle).
//! A hit after complaints is unannounced (the visit is today); otherwise it is announced
//! `inspection_notice_days` ahead. An event card can force a visit through
//! `world.events.inspection_due`; the visit clears it.

use sim_core::domain::guests::BookingStatus;
use sim_core::domain::house::{HouseSystem, Upgrade};
use sim_core::domain::household::clamp_0_100;
use sim_core::domain::ops::{TaskKind, TaskStatus};
use sim_core::domain::rules::{
    ComplianceItem, PermitStatus, RegulationTuning, Rule, RulesEvent, RulesTuning, Violation,
};
use sim_core::math::clamp_finite;
use sim_core::narration::{NarrationCard, Priority};
use sim_core::rng::{StreamId, chance};
use sim_core::{Account, Cents, Ctx, Day, SimEventKind, Tuning, World};

/// True once the household runs (or is setting up) a B&B: inspections only roll then.
pub fn is_active(world: &World) -> bool {
    world.house.guest_rooms().next().is_some()
        || world.rules.permit != PermitStatus::None
        || !world.demand.bookings.is_empty()
}

/// True if the B&B is open for business: a permit is pending or granted, or guests have
/// stayed since the last inspection. Standing checks (area, fire safety, food hygiene) only
/// apply then, so an empty, unlisted guest room is not fined.
fn is_operating(world: &World) -> bool {
    let since = world.rules.last_inspection;
    matches!(
        world.rules.permit,
        PermitStatus::Applied { .. } | PermitStatus::Granted { .. }
    ) || world.demand.bookings.values().any(|b| match b.status {
        BookingStatus::CheckedIn => true,
        BookingStatus::CheckedOut => since.is_none_or(|s| b.departure() > s),
        _ => false,
    })
}

/// True if the B&B floor area is over the cap (only possible with the risky-build toggle).
fn over_area_cap(world: &World, t: &Tuning) -> bool {
    world.house.area_used(&t.house) > world.house.area_cap(&t.house) + 1e-9
}

/// This week's inspection chance (GDD formula), clamped to 0–1.
pub fn weekly_p(world: &World, t: &Tuning) -> f64 {
    let (base, per_complaint, platform, slope) = t.rules.inspect_p;
    let r = &t.rules.regulation;
    let m = world.rules.municipality;
    let attitude = if r.attitude_ref > 0.0 {
        ((r.attitude_ref - m) / r.attitude_ref).max(0.0)
    } else {
        0.0
    };
    let mut p = base
        + per_complaint * world.rules.open_complaints() as f64
        + if world.rules.platform_breach {
            platform
        } else {
            0.0
        }
        + slope * attitude;
    if over_area_cap(world, t) {
        p += r.risky_build_p;
    }
    clamp_finite(p, 0.0, 1.0, 0.0)
}

/// Sunday roll: maybe schedule (or, after complaints, make at once) an inspection.
pub fn weekly_roll(world: &mut World, ctx: &mut Ctx) {
    if !is_active(world) || world.rules.inspection_scheduled.is_some() {
        return;
    }
    let p = weekly_p(world, ctx.tuning);
    if !chance(world.rng.stream(StreamId::Rules), p) {
        return;
    }
    let today = world.today();
    if world.rules.open_complaints() > 0 {
        inspect(world, ctx, today);
    } else {
        let day = today.plus(ctx.tuning.rules.regulation.inspection_notice_days);
        world.rules.inspection_scheduled = Some(day);
        ctx.emit(SimEventKind::Rules(RulesEvent::InspectionAnnounced(day)));
    }
}

/// Day end: run an announced or card-triggered inspection that is due today (or overdue).
pub fn run_due(world: &mut World, ctx: &mut Ctx, today: Day) {
    let due = |d: Option<Day>| d.is_some_and(|d| d <= today);
    if due(world.rules.inspection_scheduled) || due(world.events.inspection_due) {
        inspect(world, ctx, today);
    }
}

/// What an inspector finds today: evidence since the last visit, nachtregister gaps, missed
/// hygiene and legionella tasks, and the house's standing state (area cap, fire safety,
/// food hygiene registration). Each finding is a rule with a unit count.
pub fn findings(world: &World, t: &Tuning, today: Day) -> Vec<(Rule, u32)> {
    let rules = &world.rules;
    let mut found: Vec<(Rule, u32)> = rules
        .evidence
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(r, n)| (*r, *n))
        .collect();
    let mut add = |rule: Rule, n: u32| {
        if n == 0 {
            return;
        }
        match found.iter_mut().find(|(r, _)| *r == rule) {
            Some(f) => f.1 += n,
            None => found.push((rule, n)),
        }
    };
    add(Rule::Nachtregister, rules.nachtregister_gaps);
    let since = rules.last_inspection;
    let missed = |kind: TaskKind| {
        world
            .ops
            .tasks
            .values()
            .filter(|task| {
                task.kind == kind
                    && task.status == TaskStatus::Missed
                    && since.is_none_or(|s| task.deadline.day() > s)
                    && task.deadline.day() <= today
            })
            .count() as u32
    };
    add(Rule::FoodHygiene, missed(TaskKind::HygieneClean).min(1));
    add(Rule::Legionella, missed(TaskKind::LegionellaFlush).min(1));
    if world.house.guest_rooms().next().is_some() && is_operating(world) {
        add(Rule::AreaCap, over_area_cap(world, t) as u32);
        let fire_ok = world.house.has_upgrade(Upgrade::FireSafetyKit)
            && !world.house.is_broken(HouseSystem::SmokeDetectors);
        add(Rule::FireSafety, !fire_ok as u32);
        add(
            Rule::FoodHygiene,
            !rules.has(ComplianceItem::FoodHygiene) as u32,
        );
    }
    found.sort_by_key(|f| f.0);
    found
}

/// Fine for `units` of `rule` found on `today`: base × units (per-gap and per-extra-guest
/// rules), capped at the top of the fine range, ×repeat for the same rule within the
/// repeat window, × the difficulty's fine multiplier. Also returns whether it is serious.
pub fn fine_for(
    rule: Rule,
    units: u32,
    history: &[Violation],
    today: Day,
    t: &RulesTuning,
    difficulty_mult: f64,
) -> (Cents, bool) {
    let r: &RegulationTuning = &t.regulation;
    let (base, serious) = r.fine_for(rule);
    let per_unit = matches!(rule, Rule::Nachtregister | Rule::TooManyGuests);
    let n = if per_unit { units.max(1) as i64 } else { 1 };
    let mut fine = (base * n).min(t.fines.1.max(base));
    let repeat = history
        .iter()
        .any(|v| v.rule == rule && v.day.days_until(today) <= r.repeat_window_days as i64);
    if repeat {
        fine = fine.mul_bp(to_bp(t.fines.2));
    }
    (fine.mul_bp(to_bp(difficulty_mult)), serious)
}

/// A non-negative multiplier as basis points (1.0 → 10,000; non-finite counts as 1.0).
fn to_bp(mult: f64) -> i64 {
    (clamp_finite(mult, 0.0, f64::MAX, 1.0) * 10_000.0).round() as i64
}

/// Run an inspection today: fine what is found, record violations, move the municipality's
/// attitude, refuse or withdraw the permit where the rules say so, and reset the evidence.
pub fn inspect(world: &mut World, ctx: &mut Ctx, today: Day) {
    let t = ctx.tuning;
    let r = &t.rules.regulation;
    let found = findings(world, t, today);
    let d = world.events.difficulty as usize;
    let mult = t.events.difficulty.get(d).map_or(1.0, |x| x.2);
    let mut total = Cents::ZERO;
    let mut rules_found = Vec::new();
    let mut whole_home_repeat = false;
    for &(rule, units) in &found {
        let (fine, serious) = fine_for(rule, units, &world.rules.violations, today, &t.rules, mult);
        whole_home_repeat |= rule == Rule::WholeHomeRental
            && world
                .rules
                .violations
                .iter()
                .any(|v| v.rule == Rule::WholeHomeRental);
        if fine != Cents::ZERO {
            world.post(Account::Fines, -fine, format!("fine: {}", rule.key()));
        }
        world.rules.violations.push(Violation {
            rule,
            day: today,
            fine,
            serious,
        });
        total += fine;
        rules_found.push(rule);
    }
    let rules = &mut world.rules;
    let (clean_bonus, per_violation) = r.attitude_inspection;
    rules.municipality = clamp_0_100(if found.is_empty() {
        rules.municipality + clean_bonus
    } else {
        rules.municipality + per_violation * found.len() as f64
    });
    let mut events = Vec::new();
    if rules_found.contains(&Rule::NoPermit) {
        let was_pending = matches!(rules.permit, PermitStatus::Applied { .. });
        if matches!(
            rules.permit,
            PermitStatus::None | PermitStatus::Applied { .. } | PermitStatus::Refused { .. }
        ) {
            rules.permit = PermitStatus::Refused {
                until: today.plus(r.permit_refusal_days),
            };
            if was_pending {
                events.push(RulesEvent::PermitDecided { granted: false });
            }
        }
    }
    let withdraw =
        rules.serious_violations() >= r.withdraw_after_serious as usize || whole_home_repeat;
    if withdraw {
        // Only a granted permit can be withdrawn; without one the refusal is extended.
        match rules.permit {
            PermitStatus::Granted { .. } => {
                rules.permit = PermitStatus::Withdrawn { since: today };
                events.push(RulesEvent::PermitWithdrawn);
            }
            PermitStatus::Withdrawn { .. } => {}
            PermitStatus::None | PermitStatus::Applied { .. } | PermitStatus::Refused { .. } => {
                let until = today.plus(r.permit_refusal_days);
                let until = match rules.permit {
                    PermitStatus::Refused { until: u } => u.max(until),
                    _ => until,
                };
                if matches!(rules.permit, PermitStatus::Applied { .. }) {
                    events.push(RulesEvent::PermitDecided { granted: false });
                }
                rules.permit = PermitStatus::Refused { until };
            }
        }
    }
    rules.evidence.clear();
    rules.nachtregister_gaps = 0;
    rules.platform_breach = false;
    rules.inspection_scheduled = None;
    rules.last_inspection = Some(today);
    if world.events.inspection_due.is_some_and(|d| d <= today) {
        world.events.inspection_due = None;
    }
    ctx.emit(SimEventKind::Rules(RulesEvent::InspectionDone {
        violations: rules_found.clone(),
        fine: total,
    }));
    for e in events {
        ctx.emit(SimEventKind::Rules(e));
    }
    if let Some(first) = rules_found.first() {
        let card = NarrationCard::Letter {
            from: "municipality".into(),
            subject: first.key().into(),
            fine_euros: Some(total.0 / 100),
        };
        world.request_narration(card, Priority::Soon, ctx.now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use sim_core::domain::guests::Channel;
    use sim_core::domain::house::RoomRole;
    use sim_core::domain::rules::Complaint;

    /// A clean, permitted B&B: guest room, permit, every compliance item, fire kit.
    fn clean(t: &Tuning) -> World {
        let mut w = world(t);
        w.house.rooms[0].role = RoomRole::Guest;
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
        w
    }

    fn complaint(w: &mut World) {
        let id = w.ids.complaint();
        w.rules.complaints.push(Complaint {
            id,
            kind: "noise".into(),
            severity: 1,
            opened: Day(0),
            resolved: None,
        });
    }

    #[test]
    fn weekly_odds_follow_the_gdd_formula() {
        let t = Tuning::default();
        let mut w = clean(&t);
        assert!((weekly_p(&w, &t) - 0.004).abs() < 1e-12, "clean, M = 60");
        // 0.004/week ≈ 0.21/year: one inspection every ~4.8 years.
        let years: f64 = 1.0 / (0.004 * 52.18);
        assert!((years - 4.79).abs() < 0.01);
        w.rules.municipality = 90.0;
        assert!(
            (weekly_p(&w, &t) - 0.004).abs() < 1e-12,
            "no bonus above 60"
        );
        complaint(&mut w);
        complaint(&mut w);
        w.rules.platform_breach = true;
        w.rules.municipality = 30.0;
        let want = 0.004 + 0.02 + 0.03 + 0.02 * 0.5;
        assert!((weekly_p(&w, &t) - want).abs() < 1e-12);
        w.rules.municipality = f64::NAN;
        assert!(weekly_p(&w, &t).is_finite());
    }

    #[test]
    fn clean_house_passes_and_gains_attitude() {
        let t = Tuning::default();
        let mut w = clean(&t);
        assert!(findings(&w, &t, Day(10)).is_empty());
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        inspect(&mut w, &mut ctx, Day(10));
        assert_eq!(w.rules.municipality, 65.0);
        assert_eq!(w.rules.last_inspection, Some(Day(10)));
        assert!(w.finance.ledger.entries().is_empty());
        assert!(w.narration.pending.is_empty());
    }

    #[test]
    fn standing_checks_and_per_unit_fines() {
        let t = Tuning::default();
        let mut w = clean(&t);
        w.house.upgrades.clear();
        w.rules.compliance.remove(&ComplianceItem::FoodHygiene);
        w.rules.nachtregister_gaps = 4;
        w.rules.report(Rule::TooManyGuests, 2);
        let found = findings(&w, &t, Day(10));
        assert_eq!(
            found,
            vec![
                (Rule::TooManyGuests, 2),
                (Rule::Nachtregister, 4),
                (Rule::FireSafety, 1),
                (Rule::FoodHygiene, 1),
            ]
        );
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        inspect(&mut w, &mut ctx, Day(10));
        // €3,000 + €1,200 + €1,500 + €1,500.
        assert_eq!(sum(&w, Account::Fines), Cents::euros(-7200));
        assert_eq!(w.rules.municipality, 40.0);
        assert_eq!(w.rules.nachtregister_gaps, 0);
        assert!(w.rules.evidence.is_empty());
        assert_eq!(w.narration.pending.len(), 1);
    }

    #[test]
    fn repeat_within_four_years_is_one_and_a_half_times_and_cosy_halves() {
        let t = RulesTuning::default();
        let prior = vec![Violation {
            rule: Rule::FireSafety,
            day: Day(0),
            fine: Cents::euros(1500),
            serious: false,
        }];
        let f = |day, mult| fine_for(Rule::FireSafety, 1, &prior, Day(day), &t, mult).0;
        assert_eq!(f(1461, 1.0), Cents::euros(2250));
        assert_eq!(f(1462, 1.0), Cents::euros(1500));
        assert_eq!(f(1462, 0.5), Cents::euros(750));
        // Per-gap fines are capped at €9,000 before the repeat multiplier.
        let gaps = fine_for(Rule::Nachtregister, 100, &[], Day(0), &t, 1.0).0;
        assert_eq!(gaps, Cents::euros(9000));
    }

    #[test]
    fn third_serious_violation_withdraws_the_permit() {
        let t = Tuning::default();
        let mut w = clean(&t);
        let mut ev = Vec::new();
        for (k, day) in [100u32, 200, 300].into_iter().enumerate() {
            w.rules.report(Rule::NoResident, 1);
            let mut ctx = Ctx::new(&t, w.now(), &mut ev);
            inspect(&mut w, &mut ctx, Day(day));
            let withdrawn = matches!(w.rules.permit, PermitStatus::Withdrawn { .. });
            assert_eq!(withdrawn, k == 2, "after inspection {k}");
        }
        assert_eq!(w.rules.permit, PermitStatus::Withdrawn { since: Day(300) });
        assert_eq!(w.rules.serious_violations(), 3);
        let withdrawals = ev
            .iter()
            .filter(|e| e.kind == SimEventKind::Rules(RulesEvent::PermitWithdrawn))
            .count();
        assert_eq!(withdrawals, 1);
        // The second fine was a repeat: €3,000, €4,500, €4,500.
        assert_eq!(sum(&w, Account::Fines), Cents::euros(-12_000));
    }

    #[test]
    fn a_permit_never_granted_is_not_withdrawn_but_the_refusal_is_extended() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.rules.permit = PermitStatus::Applied { decision: Day(56) };
        let mut ev = Vec::new();
        for day in [10u32, 20, 30] {
            w.rules.report(Rule::NoPermit, 1);
            let mut ctx = Ctx::new(&t, w.now(), &mut ev);
            inspect(&mut w, &mut ctx, Day(day));
        }
        assert_eq!(w.rules.serious_violations(), 3);
        assert_eq!(w.rules.permit, PermitStatus::Refused { until: Day(395) });
        assert!(
            !ev.iter()
                .any(|e| e.kind == SimEventKind::Rules(RulesEvent::PermitWithdrawn))
        );
        // After the refusal year the player can apply again.
        w.clock.now = Day(395).start();
        let ctx = Ctx::new(&t, w.now(), &mut ev);
        assert_eq!(
            crate::permit::apply(&mut w, &ctx),
            sim_core::CommandOutcome::Applied
        );
    }

    #[test]
    fn an_empty_guest_room_without_a_permit_is_not_fined() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.house.rooms[0].role = RoomRole::Guest;
        assert!(findings(&w, &t, Day(10)).is_empty(), "not operating yet");
        w.rules.permit = PermitStatus::Applied { decision: Day(56) };
        let found: Vec<Rule> = findings(&w, &t, Day(10)).into_iter().map(|f| f.0).collect();
        assert_eq!(found, vec![Rule::FireSafety, Rule::FoodHygiene]);
    }

    #[test]
    fn whole_home_rental_twice_withdraws_at_once() {
        let t = Tuning::default();
        let mut w = clean(&t);
        let mut ev = Vec::new();
        for day in [100, 200] {
            w.rules.report(Rule::WholeHomeRental, 1);
            let mut ctx = Ctx::new(&t, w.now(), &mut ev);
            inspect(&mut w, &mut ctx, Day(day));
        }
        assert_eq!(w.rules.permit, PermitStatus::Withdrawn { since: Day(200) });
    }

    #[test]
    fn no_permit_finding_refuses_the_permit_for_a_year() {
        let t = Tuning::default();
        let mut w = world(&t);
        add_booking(
            &mut w,
            Day(3),
            vec![Cents::euros(90)],
            2,
            Channel::OwnWebsite,
        );
        w.rules.report(Rule::NoPermit, 1);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        inspect(&mut w, &mut ctx, Day(10));
        assert_eq!(w.rules.permit, PermitStatus::Refused { until: Day(375) });
    }

    #[test]
    fn announced_visit_and_card_forced_visit_run_and_clear() {
        let t = Tuning::default();
        let mut w = clean(&t);
        w.rules.inspection_scheduled = Some(Day(7));
        w.events.inspection_due = Some(Day(9));
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        run_due(&mut w, &mut ctx, Day(6));
        assert_eq!(w.rules.last_inspection, None);
        run_due(&mut w, &mut ctx, Day(7));
        assert_eq!(w.rules.last_inspection, Some(Day(7)));
        assert_eq!(w.rules.inspection_scheduled, None);
        assert_eq!(
            w.events.inspection_due,
            Some(Day(9)),
            "a later card visit stays"
        );
        run_due(&mut w, &mut ctx, Day(9));
        assert_eq!(w.rules.last_inspection, Some(Day(9)));
        assert_eq!(w.events.inspection_due, None);
    }

    #[test]
    fn roll_is_unannounced_after_complaints_and_announced_otherwise() {
        let mut t = Tuning::default();
        t.rules.inspect_p = (1.0, 0.0, 0.0, 0.0);
        let mut w = clean(&t);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        weekly_roll(&mut w, &mut ctx);
        assert_eq!(w.rules.inspection_scheduled, Some(Day(7)));
        assert_eq!(w.rules.last_inspection, None);
        weekly_roll(&mut w, &mut ctx);
        assert_eq!(w.rules.inspection_scheduled, Some(Day(7)), "one at a time");
        let mut w = clean(&t);
        complaint(&mut w);
        weekly_roll(&mut w, &mut ctx);
        assert_eq!(w.rules.last_inspection, Some(Day(0)));
        // No B&B, no roll.
        let mut w = world(&t);
        weekly_roll(&mut w, &mut ctx);
        assert_eq!(w.rules.inspection_scheduled, None);
    }
}
