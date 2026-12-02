//! Household commands: opening choice, family time, days off, quiet hours, the teen deal
//! and courses. GDD: "Family and household", "Operations" (Skills), "Progression"
//! (Opening choice).

use sim_core::domain::household::{
    FamilyTime, HouseholdCommand, HouseholdEvent, MemberRole, MemberTrait, Need, OpeningChoice,
    Skill, clamp_0_100,
};
use sim_core::{Account, CommandOutcome, Ctx, Day, SimEventKind, World};

fn reject(reason: &str) -> CommandOutcome {
    CommandOutcome::Rejected(reason.into())
}

/// Apply a household command.
pub fn handle(world: &mut World, cmd: &HouseholdCommand, ctx: &mut Ctx) -> CommandOutcome {
    match cmd {
        HouseholdCommand::ChooseOpening(c) => choose_opening(world, *c, ctx),
        HouseholdCommand::PlanFamilyTime { kind, day } => plan_family_time(world, *kind, *day),
        HouseholdCommand::TakeDayOff(day) => {
            if *day < world.today() {
                return reject("day_in_past");
            }
            if !world.household.days_off.insert(*day) {
                return reject("already_planned");
            }
            CommandOutcome::Applied
        }
        HouseholdCommand::SetQuietHours(q) => {
            if q.is_some_and(|(a, b)| a >= 24 || b >= 24 || a == b) {
                return reject("invalid_hours");
            }
            world.household.quiet_hours = *q;
            CommandOutcome::Applied
        }
        HouseholdCommand::SetTeenDeal(cents) => set_teen_deal(world, *cents, ctx),
        HouseholdCommand::TakeCourse(skill) => take_course(world, *skill, ctx),
    }
}

/// Day-1 opening choice, once. Sets the host's free hours (part-time job: about 25 a week).
/// Income lines are posted by `sim-rules`. When the partner goes part-time, partner harmony
/// moves by trait: a Cook or Handy partner likes it, others less so.
fn choose_opening(world: &mut World, choice: OpeningChoice, ctx: &mut Ctx) -> CommandOutcome {
    let t = &ctx.tuning.household;
    let hh = &mut world.household;
    if hh.opening.is_some() {
        return reject("opening_already_chosen");
    }
    hh.opening = Some(choice);
    hh.host_hours_free_week = match choice {
        OpeningChoice::PartTimeJob => Some(t.part_time_free_hours),
        OpeningChoice::QuitJob | OpeningChoice::PartnerPartTime => None,
    };
    if choice == OpeningChoice::PartnerPartTime {
        for m in hh
            .members
            .iter_mut()
            .filter(|m| m.role == MemberRole::Partner)
        {
            let likes = m
                .traits
                .iter()
                .any(|x| matches!(x, MemberTrait::Cook | MemberTrait::Handy));
            let (good, bad) = t.partner_part_time_harmony;
            m.harmony = clamp_0_100(m.harmony + if likes { good } else { bad });
        }
    }
    CommandOutcome::Applied
}

/// Plan family time on a day (today or later). A trip needs a resident at home, so it is
/// refused on a night with guests (an innsitter can lift this once OPS-1 adds one).
fn plan_family_time(world: &mut World, kind: FamilyTime, day: Day) -> CommandOutcome {
    if day < world.today() {
        return reject("day_in_past");
    }
    if world.household.planned.contains(&(day, kind)) {
        return reject("already_planned");
    }
    if kind == FamilyTime::Trip && world.demand.guests_on(day) > 0 {
        return reject("trip_needs_resident");
    }
    world.household.planned.push((day, kind));
    CommandOutcome::Applied
}

/// Agree, change or end the teen's pocket-money deal. A deal at or above the fair rate
/// (€8 per turnover) raises the teen's Pride once; losing a fair deal takes it back.
/// An Entrepreneur teen cares twice as much. OPS-1 pays per turnover.
fn set_teen_deal(world: &mut World, cents: Option<i64>, ctx: &mut Ctx) -> CommandOutcome {
    let t = &ctx.tuning.household;
    let hh = &mut world.household;
    if !hh.members.iter().any(|m| m.role == MemberRole::Teen) {
        return reject("no_teen");
    }
    if cents.is_some_and(|c| c <= 0) {
        return reject("invalid_amount");
    }
    let fair = |c: Option<i64>| c.is_some_and(|c| c >= t.teen_fair_pay.0);
    let delta = match (fair(hh.teen_deal_cents), fair(cents)) {
        (false, true) => t.teen_deal_pride,
        (true, false) => -t.teen_deal_pride,
        _ => 0.0,
    };
    hh.teen_deal_cents = cents;
    for m in hh.members.iter_mut().filter(|m| m.role == MemberRole::Teen) {
        let k = if m.traits.contains(&MemberTrait::Entrepreneur) {
            2.0
        } else {
            1.0
        };
        crate::needs::bump(m, Need::Pride, delta * k);
    }
    CommandOutcome::Applied
}

/// A short course: costs €250 (ledger, `Fees`) and 8 hours (counted in the host's hours),
/// and raises the skill one level (max 5). Refused if it would take cash past the
/// overdraft limit.
fn take_course(world: &mut World, skill: Skill, ctx: &mut Ctx) -> CommandOutcome {
    let (cost, hours) = ctx.tuning.household.course;
    let Some(host) = world.household.host.as_ref() else {
        return reject("no_host");
    };
    let level = host.skill(skill);
    if level >= 5 {
        return reject("skill_maxed");
    }
    if world.cash() - cost < ctx.tuning.finance.overdraft_limit {
        return reject("insufficient_funds");
    }
    world.post(Account::Fees, -cost, "course");
    if let Some(host) = world.household.host.as_mut() {
        host.skills.insert(skill, (level + 1, 0.0));
        host.hours_week += hours;
        host.hours_year += hours;
    }
    ctx.emit(SimEventKind::Household(HouseholdEvent::SkillUp(
        skill,
        level + 1,
    )));
    CommandOutcome::Applied
}

#[cfg(test)]
mod tests {
    use crate::HouseholdSystem;
    use crate::testutil::*;
    use sim_core::domain::household::*;
    use sim_core::money::Cents;
    use sim_core::{CommandOutcome, Day, PlayerCommand, Subsystem, Tuning, World};

    fn cmd(w: &mut World, t: &Tuning, c: HouseholdCommand) -> CommandOutcome {
        let pc = PlayerCommand::Household(c);
        let mut out = CommandOutcome::NotHandled;
        run(w, t, |w, ctx| {
            out = HouseholdSystem.handle_command(w, &pc, ctx)
        });
        out
    }

    fn rejected(r: &str) -> CommandOutcome {
        CommandOutcome::Rejected(r.into())
    }

    fn harmony(w: &World, role: MemberRole) -> f64 {
        w.household
            .members
            .iter()
            .find(|m| m.role == role)
            .unwrap()
            .harmony
    }

    #[test]
    fn opening_choice_once_and_sets_availability() {
        let t = Tuning::default();
        let mut w = world(&t);
        let c = HouseholdCommand::ChooseOpening(OpeningChoice::PartTimeJob);
        assert_eq!(cmd(&mut w, &t, c.clone()), CommandOutcome::Applied);
        assert_eq!(w.household.host_hours_free_week, Some(25.0));
        assert_eq!(cmd(&mut w, &t, c), rejected("opening_already_chosen"));
        // The default partner is a Cook and likes going part-time.
        let mut w = world(&t);
        let c = HouseholdCommand::ChooseOpening(OpeningChoice::PartnerPartTime);
        assert_eq!(cmd(&mut w, &t, c), CommandOutcome::Applied);
        assert_eq!(harmony(&w, MemberRole::Partner), 75.0);
        assert_eq!(w.household.host_hours_free_week, None);
    }

    #[test]
    fn family_time_and_days_off_validate() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.clock.now = Day(3).start();
        let plan = |kind, day| HouseholdCommand::PlanFamilyTime { kind, day };
        assert_eq!(
            cmd(&mut w, &t, plan(FamilyTime::Dinner, Day(2))),
            rejected("day_in_past")
        );
        assert_eq!(
            cmd(&mut w, &t, plan(FamilyTime::Dinner, Day(3))),
            CommandOutcome::Applied
        );
        assert_eq!(
            cmd(&mut w, &t, plan(FamilyTime::Dinner, Day(3))),
            rejected("already_planned")
        );
        let attic = room(&w, "attic");
        book(&mut w, attic, Day(5), 2, 1, 0.0);
        assert_eq!(
            cmd(&mut w, &t, plan(FamilyTime::Trip, Day(6))),
            rejected("trip_needs_resident")
        );
        assert_eq!(
            cmd(&mut w, &t, plan(FamilyTime::Trip, Day(7))),
            CommandOutcome::Applied
        );
        assert_eq!(
            cmd(&mut w, &t, HouseholdCommand::TakeDayOff(Day(4))),
            CommandOutcome::Applied
        );
        assert_eq!(
            cmd(&mut w, &t, HouseholdCommand::TakeDayOff(Day(4))),
            rejected("already_planned")
        );
        assert!(w.household.host_off_on(Day(4)));
        assert!(!w.household.host_off_on(Day(5)));
    }

    #[test]
    fn quiet_hours_validate() {
        let t = Tuning::default();
        let mut w = world(&t);
        let q = |x| HouseholdCommand::SetQuietHours(x);
        assert_eq!(
            cmd(&mut w, &t, q(Some((22, 22)))),
            rejected("invalid_hours")
        );
        assert_eq!(
            cmd(&mut w, &t, q(Some((22, 24)))),
            rejected("invalid_hours")
        );
        assert_eq!(cmd(&mut w, &t, q(Some((22, 7)))), CommandOutcome::Applied);
        assert_eq!(w.household.quiet_hours, Some((22, 7)));
        assert_eq!(cmd(&mut w, &t, q(None)), CommandOutcome::Applied);
        assert_eq!(w.household.quiet_hours, None);
    }

    #[test]
    fn fair_teen_deal_raises_pride_once() {
        let t = Tuning::default();
        let mut w = world(&t);
        let deal = |c| HouseholdCommand::SetTeenDeal(c);
        assert_eq!(cmd(&mut w, &t, deal(Some(0))), rejected("invalid_amount"));
        assert_eq!(cmd(&mut w, &t, deal(Some(500))), CommandOutcome::Applied);
        assert_eq!(need(&w, MemberRole::Teen, Need::Pride), 70.0);
        cmd(&mut w, &t, deal(Some(800)));
        assert_eq!(need(&w, MemberRole::Teen, Need::Pride), 75.0);
        cmd(&mut w, &t, deal(Some(1000)));
        assert_eq!(need(&w, MemberRole::Teen, Need::Pride), 75.0);
        cmd(&mut w, &t, deal(None));
        assert_eq!(need(&w, MemberRole::Teen, Need::Pride), 70.0);
        w.household.members.retain(|m| m.role != MemberRole::Teen);
        assert_eq!(cmd(&mut w, &t, deal(Some(800))), rejected("no_teen"));
    }

    #[test]
    fn course_costs_money_and_hours_and_raises_skill() {
        let t = Tuning::default();
        let mut w = world(&t);
        let c = HouseholdCommand::TakeCourse(Skill::Hospitality);
        assert_eq!(cmd(&mut w, &t, c.clone()), CommandOutcome::Applied);
        let h = w.household.host.as_ref().unwrap();
        assert_eq!(h.skill(Skill::Hospitality), 3);
        assert_eq!((h.hours_week, h.hours_year), (8.0, 8.0));
        assert_eq!(w.cash(), Cents::euros(9000 - 250));
        cmd(&mut w, &t, c.clone());
        cmd(&mut w, &t, c.clone());
        assert_eq!(cmd(&mut w, &t, c), rejected("skill_maxed"));
        // Not past the −€2,500 overdraft limit.
        w.finance.ledger = sim_core::Ledger::new(Cents::euros(-2300));
        assert_eq!(
            cmd(&mut w, &t, HouseholdCommand::TakeCourse(Skill::Admin)),
            rejected("insufficient_funds")
        );
    }
}
