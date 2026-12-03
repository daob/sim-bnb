//! The B&B permit, the registration-number gate for platform listings, compliance items,
//! and the nightly breach checks that become evidence for the next inspection.
//! GDD: "Rules and regulation" (Rule set: Diemen, Abstractions).
//!
//! Paperwork is direct for now: the host's minutes are logged when the command is applied.
//! Once OPS-1's task board exists this can become a `TaskKind::Paperwork` task instead.

use sim_core::domain::guests::{BookingStatus, Channel};
use sim_core::domain::household::{FamilyTime, WorkKind, clamp_0_100};
use sim_core::domain::ops::HelpKind;
use sim_core::domain::rules::{ComplianceItem, PermitStatus, PolicyCard, Rule, RulesEvent};
use sim_core::{Account, Cents, CommandOutcome, Ctx, Day, SimEventKind, World};

/// Platform channels: listing there needs a registration number, and the platform's data
/// is what `F_platform` in the inspection odds looks at.
pub fn is_platform(channel: Channel) -> bool {
    matches!(channel, Channel::PlatformA | Channel::PlatformB)
}

/// Log the host's paperwork minutes (direct until OPS-1 adds paperwork tasks).
fn log_paperwork(world: &mut World, ctx: &Ctx, minutes: u32) {
    if let Some(host) = world.household.host.as_mut() {
        host.log_work(minutes, WorkKind::Admin, &ctx.tuning.household);
    }
}

/// `RulesCommand::ApplyForPermit`: pay the fee, do the paperwork, decision in ~8 weeks.
/// Refused while pending or granted, during a refusal year, after withdrawal, and while a
/// permit-quota policy is in effect.
pub fn apply(world: &mut World, ctx: &Ctx) -> CommandOutcome {
    let today = world.today();
    let reject = |k: &str| CommandOutcome::Rejected(k.into());
    match world.rules.permit {
        PermitStatus::Granted { .. } => return reject("permit_already_granted"),
        PermitStatus::Applied { .. } => return reject("permit_pending"),
        PermitStatus::Withdrawn { .. } => return reject("permit_withdrawn"),
        PermitStatus::Refused { until } if today < until => return reject("permit_refused"),
        PermitStatus::None | PermitStatus::Refused { .. } => {}
    }
    if world
        .rules
        .active_policies(today)
        .any(|c| c == PolicyCard::PermitQuota)
    {
        return reject("permit_quota");
    }
    let (fee, days) = ctx.tuning.rules.permit;
    if fee != Cents::ZERO {
        world.post(Account::Fees, -fee, "permit application");
    }
    log_paperwork(
        world,
        ctx,
        ctx.tuning.rules.regulation.permit_paperwork_minutes,
    );
    world.rules.permit = PermitStatus::Applied {
        decision: today.plus(days),
    };
    CommandOutcome::Applied
}

/// Decide a pending application on its decision day. It is refused (for a year) when a
/// no-permit violation was found in the past refusal period or a permit quota is in force.
pub fn decide(world: &mut World, ctx: &mut Ctx, today: Day) {
    let PermitStatus::Applied { decision } = world.rules.permit else {
        return;
    };
    if today < decision {
        return;
    }
    let r = &ctx.tuning.rules.regulation;
    let recent_no_permit = world.rules.violations.iter().any(|v| {
        v.rule == Rule::NoPermit && v.day.days_until(today) < r.permit_refusal_days as i64
    });
    let quota = world
        .rules
        .active_policies(today)
        .any(|c| c == PolicyCard::PermitQuota);
    let granted = !recent_no_permit && !quota;
    world.rules.permit = if granted {
        PermitStatus::Granted { since: today }
    } else {
        PermitStatus::Refused {
            until: today.plus(r.permit_refusal_days),
        }
    };
    ctx.emit(SimEventKind::Rules(RulesEvent::PermitDecided { granted }));
}

/// Reinstate a withdrawn permit once progression granted the appeal against that
/// withdrawal (PRG-1, `ProgressState::appeal`). Earlier serious violations stop counting
/// toward withdrawal; the next withdrawal is final.
pub fn reinstate_after_appeal(world: &mut World, ctx: &mut Ctx, today: Day) {
    let PermitStatus::Withdrawn { since } = world.rules.permit else {
        return;
    };
    let granted = world
        .progress
        .appeal
        .as_ref()
        .is_some_and(|a| a.withdrawn_since == since && a.outcome == Some(true));
    if granted {
        world.rules.permit = PermitStatus::Granted { since: today };
        world.rules.permit_reinstated = Some(today);
        ctx.emit(SimEventKind::Rules(RulesEvent::PermitDecided {
            granted: true,
        }));
    }
}

/// `RulesCommand::Complete`: pay the item's fee and do its paperwork once.
pub fn complete(world: &mut World, ctx: &Ctx, item: ComplianceItem) -> CommandOutcome {
    if world.rules.has(item) {
        return CommandOutcome::Rejected("already_done".into());
    }
    let cost = ctx
        .tuning
        .rules
        .compliance_costs
        .iter()
        .find(|(i, _)| *i == item)
        .map_or(Cents::ZERO, |&(_, c)| c);
    if cost != Cents::ZERO {
        world.post(Account::Fees, -cost, "compliance");
    }
    log_paperwork(world, ctx, ctx.tuning.rules.regulation.minutes_for(item));
    world.rules.compliance.insert(item);
    if item == ComplianceItem::RegistrationNumber {
        // A registration number ends every delisting grace period.
        world.rules.unregistered_listing.clear();
    }
    CommandOutcome::Applied
}

/// Registration gate: a platform listing without a registration number is delisted once it
/// has been up for `delist_after_days`; the platform's data then counts as a breach.
pub fn check_listings(world: &mut World, ctx: &mut Ctx, today: Day) {
    let registered = world.rules.has(ComplianceItem::RegistrationNumber);
    let grace = ctx.tuning.rules.regulation.delist_after_days as i64;
    let listed: Vec<Channel> = world
        .demand
        .channels
        .iter()
        .filter(|(c, l)| l.listed && is_platform(**c))
        .map(|(c, _)| *c)
        .collect();
    let rules = &mut world.rules;
    rules
        .unregistered_listing
        .retain(|c, _| !registered && listed.contains(c));
    if registered {
        return;
    }
    for channel in listed {
        let since = *rules.unregistered_listing.entry(channel).or_insert(today);
        if since.days_until(today) >= grace {
            rules.unregistered_listing.remove(&channel);
            rules.platform_breach = true;
            if let Some(l) = world.demand.channels.get_mut(&channel) {
                l.listed = false;
            }
            ctx.emit(SimEventKind::Rules(RulesEvent::Delisted(channel)));
        }
    }
}

/// Tonight's breach checks (run at day end, after the night's money is posted): paid stays
/// without a permit or registration number, the 4-guest cap, resident present (a planned
/// family trip with no innsitter), whole-home rental and the night cap. Each breach is
/// evidence for the next inspection; the ones platforms can see set `platform_breach`.
pub fn observe_night(world: &mut World, ctx: &mut Ctx, today: Day) {
    let r = &ctx.tuning.rules.regulation;
    let tonight: Vec<_> = world
        .demand
        .bookings
        .values()
        .filter(|b| b.status == BookingStatus::CheckedIn && b.covers_night(today))
        .map(|b| {
            let paid = b.price_on(today).is_some_and(|p| p > Cents::ZERO);
            (b.id, b.channel, b.party as u32, paid)
        })
        .collect();
    if tonight.is_empty() {
        world.rules.no_resident_streak = 0;
        return;
    }
    let max_guests = ctx.tuning.demand.max_guests;
    let guests: u32 = tonight.iter().map(|t| t.2).sum();
    let paid_rooms = tonight.iter().filter(|t| t.3).count() as u32;
    let trip = world
        .household
        .planned
        .iter()
        .any(|&(d, k)| d == today && k == FamilyTime::Trip);
    let innsitter = world
        .ops
        .staff
        .iter()
        .any(|s| s.kind == HelpKind::Innsitter);
    let registered = world.rules.has(ComplianceItem::RegistrationNumber);
    let permitted = world.rules.permitted();
    let cap = world.rules.night_cap(today);
    let rules = &mut world.rules;
    let mut flagged = Vec::new();
    for &(id, channel, party, paid) in &tonight {
        if !paid {
            continue;
        }
        let platform = is_platform(channel);
        if !permitted {
            rules.report(Rule::NoPermit, 1);
            rules.platform_breach |= platform;
            if rules.unpermitted.insert(id) {
                flagged.push(id);
            }
        }
        if !registered {
            rules.report(Rule::NoRegistration, 1);
            rules.platform_breach |= platform;
        }
        if platform && party > max_guests {
            rules.platform_breach = true;
        }
    }
    if guests > max_guests {
        let extra = guests - max_guests;
        let seen = rules.evidence.entry(Rule::TooManyGuests).or_insert(0);
        *seen = (*seen).max(extra);
        rules.goodwill = clamp_0_100(rules.goodwill + r.goodwill_over_cap);
    }
    if trip && !innsitter {
        rules.report(Rule::NoResident, 1);
        rules.no_resident_streak += 1;
        if rules.no_resident_streak == r.whole_home_nights {
            rules.report(Rule::WholeHomeRental, 1);
        }
    } else {
        rules.no_resident_streak = 0;
    }
    rules.paid_nights_ytd += paid_rooms;
    if let Some(cap) = cap
        && rules.paid_nights_ytd > cap
    {
        rules.report(Rule::NightCap, paid_rooms);
    }
    for id in flagged {
        ctx.emit(SimEventKind::Rules(RulesEvent::UnpermittedStay(id)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use sim_core::Tuning;
    use sim_core::domain::guests::ChannelListing;

    fn ctx_at<'a>(t: &'a Tuning, w: &World, ev: &'a mut Vec<sim_core::SimEvent>) -> Ctx<'a> {
        Ctx::new(t, w.now(), ev)
    }

    #[test]
    fn a_granted_appeal_reinstates_the_permit_once() {
        use sim_core::domain::progress::Appeal;
        use sim_core::domain::rules::Violation;
        let t = Tuning::default();
        let mut w = world(&t);
        for _ in 0..3 {
            w.rules.violations.push(Violation {
                rule: Rule::NoResident,
                day: Day(10),
                fine: Cents::euros(3000),
                serious: true,
            });
        }
        w.rules.permit = PermitStatus::Withdrawn { since: Day(10) };
        let mut appeal = Appeal {
            withdrawn_since: Day(10),
            decision: Day(100),
            violations_at_open: 3,
            unpermitted_at_open: 0,
            outcome: None,
        };
        w.progress.appeal = Some(appeal.clone());
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        reinstate_after_appeal(&mut w, &mut ctx, Day(50));
        assert!(
            matches!(w.rules.permit, PermitStatus::Withdrawn { .. }),
            "pending"
        );
        appeal.outcome = Some(true);
        w.progress.appeal = Some(appeal.clone());
        reinstate_after_appeal(&mut w, &mut ctx, Day(101));
        assert_eq!(w.rules.permit, PermitStatus::Granted { since: Day(101) });
        assert_eq!(w.rules.serious_violations(), 0, "old strikes stop counting");
        // A later withdrawal is not covered by the used appeal.
        w.rules.permit = PermitStatus::Withdrawn { since: Day(300) };
        reinstate_after_appeal(&mut w, &mut ctx, Day(301));
        assert!(matches!(w.rules.permit, PermitStatus::Withdrawn { .. }));
        let granted = ev
            .iter()
            .filter(|e| e.kind == SimEventKind::Rules(RulesEvent::PermitDecided { granted: true }))
            .count();
        assert_eq!(granted, 1);
    }

    #[test]
    fn apply_pays_fee_logs_paperwork_and_is_decided_after_eight_weeks() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        assert_eq!(apply(&mut w, &ctx), CommandOutcome::Applied);
        assert_eq!(sum(&w, Account::Fees), Cents::euros(-400));
        assert_eq!(w.household.host.as_ref().unwrap().hours_year, 2.0);
        assert_eq!(w.rules.permit, PermitStatus::Applied { decision: Day(56) });
        assert_eq!(
            apply(&mut w, &ctx),
            CommandOutcome::Rejected("permit_pending".into())
        );
        decide(&mut w, &mut ctx, Day(55));
        assert!(matches!(w.rules.permit, PermitStatus::Applied { .. }));
        decide(&mut w, &mut ctx, Day(56));
        assert_eq!(w.rules.permit, PermitStatus::Granted { since: Day(56) });
        assert_eq!(
            apply(&mut w, &ctx),
            CommandOutcome::Rejected("permit_already_granted".into())
        );
        assert!(ev.contains(&sim_core::SimEvent {
            at: w.now(),
            kind: SimEventKind::Rules(RulesEvent::PermitDecided { granted: true })
        }));
    }

    #[test]
    fn unpermitted_stays_get_the_application_refused_for_a_year() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.rules.violations.push(sim_core::domain::rules::Violation {
            rule: Rule::NoPermit,
            day: Day(10),
            fine: Cents::euros(4500),
            serious: true,
        });
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        apply(&mut w, &ctx);
        decide(&mut w, &mut ctx, Day(56));
        assert_eq!(w.rules.permit, PermitStatus::Refused { until: Day(421) });
        w.clock.now = Day(420).start();
        assert_eq!(
            apply(&mut w, &ctx),
            CommandOutcome::Rejected("permit_refused".into())
        );
        w.clock.now = Day(421).start();
        assert_eq!(apply(&mut w, &ctx), CommandOutcome::Applied);
    }

    #[test]
    fn compliance_items_cost_once() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        let ctx = ctx_at(&t, &w, &mut ev);
        let item = ComplianceItem::MusicLicence;
        assert_eq!(complete(&mut w, &ctx, item), CommandOutcome::Applied);
        assert_eq!(
            complete(&mut w, &ctx, item),
            CommandOutcome::Rejected("already_done".into())
        );
        assert_eq!(sum(&w, Account::Fees), Cents::euros(-120));
        assert!(w.rules.has(item));
    }

    #[test]
    fn platforms_delist_an_unregistered_listing_after_three_days() {
        let t = Tuning::default();
        let mut w = world(&t);
        let listing = ChannelListing {
            listed: true,
            since: Some(Day(0)),
        };
        w.demand
            .channels
            .insert(Channel::PlatformA, listing.clone());
        w.demand.channels.insert(Channel::OwnWebsite, listing);
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        for d in 0..3 {
            check_listings(&mut w, &mut ctx, Day(d));
            assert!(w.demand.channels[&Channel::PlatformA].listed);
        }
        check_listings(&mut w, &mut ctx, Day(3));
        assert!(!w.demand.channels[&Channel::PlatformA].listed);
        assert!(
            w.demand.channels[&Channel::OwnWebsite].listed,
            "direct stays"
        );
        assert!(w.rules.platform_breach);
        assert!(
            ctx.emitted()
                .iter()
                .any(|e| e.kind == SimEventKind::Rules(RulesEvent::Delisted(Channel::PlatformA)))
        );
        // With a registration number the listing stays up.
        let mut w = world(&t);
        w.rules
            .compliance
            .insert(ComplianceItem::RegistrationNumber);
        w.demand.channels.insert(
            Channel::PlatformB,
            ChannelListing {
                listed: true,
                since: None,
            },
        );
        for d in 0..10 {
            check_listings(&mut w, &mut ctx, Day(d));
        }
        assert!(w.demand.channels[&Channel::PlatformB].listed);
    }

    #[test]
    fn paid_stays_without_a_permit_are_flagged_once_per_booking() {
        let t = Tuning::default();
        let mut w = world(&t);
        let id = add_booking(
            &mut w,
            Day(5),
            vec![Cents::euros(100); 3],
            2,
            Channel::PlatformA,
        );
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        for d in 5..8 {
            observe_night(&mut w, &mut ctx, Day(d));
        }
        assert_eq!(w.rules.evidence[&Rule::NoPermit], 3);
        assert_eq!(w.rules.evidence[&Rule::NoRegistration], 3);
        assert!(w.rules.platform_breach);
        assert!(w.rules.unpermitted.contains(&id));
        let flags = ev
            .iter()
            .filter(|e| e.kind == SimEventKind::Rules(RulesEvent::UnpermittedStay(id)))
            .count();
        assert_eq!(flags, 1);
        assert_eq!(w.rules.paid_nights_ytd, 3);
    }

    #[test]
    fn permitted_stays_are_clean_and_unpaid_nights_do_not_count() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.rules.permit = PermitStatus::Granted { since: Day(0) };
        w.rules
            .compliance
            .insert(ComplianceItem::RegistrationNumber);
        add_booking(
            &mut w,
            Day(5),
            vec![Cents::euros(100)],
            2,
            Channel::PlatformA,
        );
        add_booking(&mut w, Day(6), vec![Cents::ZERO], 2, Channel::HostNetwork);
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        observe_night(&mut w, &mut ctx, Day(5));
        w.rules.permit = PermitStatus::None;
        observe_night(&mut w, &mut ctx, Day(6));
        assert!(w.rules.evidence.is_empty() && !w.rules.platform_breach);
    }

    #[test]
    fn guest_cap_resident_and_whole_home_rental() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.rules.permit = PermitStatus::Granted { since: Day(0) };
        w.rules
            .compliance
            .insert(ComplianceItem::RegistrationNumber);
        add_booking(
            &mut w,
            Day(1),
            vec![Cents::euros(90); 4],
            3,
            Channel::OwnWebsite,
        );
        add_booking(
            &mut w,
            Day(1),
            vec![Cents::euros(90); 4],
            3,
            Channel::PlatformB,
        );
        for d in 1..5 {
            w.household.planned.push((Day(d), FamilyTime::Trip));
        }
        let mut ev = Vec::new();
        let mut ctx = ctx_at(&t, &w, &mut ev);
        for d in 1..5 {
            observe_night(&mut w, &mut ctx, Day(d));
        }
        assert_eq!(
            w.rules.evidence[&Rule::TooManyGuests],
            2,
            "most extra guests"
        );
        assert_eq!(w.rules.evidence[&Rule::NoResident], 4);
        assert_eq!(w.rules.evidence[&Rule::WholeHomeRental], 1);
        assert_eq!(w.rules.goodwill, 30.0, "−10 per night over the cap");
        assert!(!w.rules.platform_breach, "no platform booking over the cap");
    }
}
