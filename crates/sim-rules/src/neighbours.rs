//! Neighbour goodwill and complaints. GDD: "Rules and regulation" (Good landlordship,
//! Municipality attitude), "Events" (community).
//!
//! Goodwill (0–100) drifts back toward its baseline, wears a little with every guest-night
//! and drops with each new complaint. The daily complaint chance grows with guests and with
//! lost goodwill. A complaint lowers the municipality's attitude; without the
//! good-landlordship item complaints count double. Talking to the neighbour resolves a
//! complaint and earns goodwill back; an ignored one lapses after a month.

use sim_core::domain::household::{WorkKind, clamp_0_100};
use sim_core::domain::rules::{Complaint, ComplianceItem, RulesEvent};
use sim_core::ids::ComplaintId;
use sim_core::math::clamp_finite;
use sim_core::rng::{StreamId, chance, range_inclusive};
use sim_core::{CommandOutcome, Ctx, Day, SimEventKind, World};

/// Complaint effects multiplier: ×`landlordship_mult` without good landlordship.
fn complaint_mult(world: &World, ctx: &Ctx) -> f64 {
    if world.rules.has(ComplianceItem::GoodLandlordship) {
        1.0
    } else {
        ctx.tuning.rules.regulation.landlordship_mult
    }
}

/// Daily complaint chance for `guests` guest-nights at goodwill `goodwill`.
pub fn complaint_p(per_guest_night: f64, guests: u32, goodwill: f64) -> f64 {
    let p = per_guest_night * guests as f64 * (100.0 - goodwill).max(0.0) / 50.0;
    clamp_finite(p, 0.0, 1.0, 0.0)
}

/// Day end: goodwill drift and wear, maybe a new complaint, the municipality's slow
/// recovery while no complaint is open, and lapsing old complaints.
pub fn daily(world: &mut World, ctx: &mut Ctx, today: Day) {
    let r = &ctx.tuning.rules.regulation;
    let guests = world.demand.guests_on(today);
    let (baseline, drift) = r.goodwill_baseline;
    let g = world.rules.goodwill;
    let g = if g < baseline {
        (g + drift).min(baseline)
    } else {
        (g - drift).max(baseline)
    };
    world.rules.goodwill = clamp_0_100(g + r.goodwill_per_guest_night * guests as f64);

    if guests > 0 {
        let p = complaint_p(r.complaint_p_per_guest_night, guests, world.rules.goodwill);
        let rng = world.rng.stream(StreamId::Rules);
        if chance(rng, p) && !r.complaint_kinds.is_empty() {
            let k = range_inclusive(rng, 0, r.complaint_kinds.len() as i64 - 1) as usize;
            let severity = range_inclusive(rng, 1, 3) as u8;
            let kind = r.complaint_kinds[k].clone();
            open(world, ctx, kind, severity, today);
        }
    }

    let m = world.rules.municipality;
    if world.rules.open_complaints() == 0 && m < r.attitude_ref {
        world.rules.municipality =
            clamp_0_100((m + r.attitude_recovery_per_day).min(r.attitude_ref));
    }

    let expire = r.complaint_expire_days as i64;
    let mut lapsed = Vec::new();
    for c in world.rules.complaints.iter_mut() {
        if c.resolved.is_none() && c.opened.days_until(today) >= expire {
            c.resolved = Some(today);
            lapsed.push(c.id);
        }
    }
    for id in lapsed {
        ctx.emit(SimEventKind::Rules(RulesEvent::ComplaintResolved(id)));
    }
}

/// Open a neighbour complaint: goodwill and attitude drop (double without landlordship).
pub fn open(world: &mut World, ctx: &mut Ctx, kind: String, severity: u8, today: Day) {
    let r = &ctx.tuning.rules.regulation;
    let mult = complaint_mult(world, ctx);
    let id = world.ids.complaint();
    let rules = &mut world.rules;
    rules.complaints.push(Complaint {
        id,
        kind,
        severity,
        opened: today,
        resolved: None,
    });
    rules.goodwill =
        clamp_0_100(rules.goodwill + r.goodwill_per_complaint * severity as f64 * mult);
    rules.municipality = clamp_0_100(rules.municipality + r.attitude_per_complaint * mult);
    ctx.emit(SimEventKind::Rules(RulesEvent::ComplaintOpened(id)));
}

/// `RulesCommand::TalkToNeighbour`: half an hour of the host's time resolves an open
/// complaint and earns goodwill.
pub fn talk(world: &mut World, ctx: &mut Ctx, id: ComplaintId) -> CommandOutcome {
    let (minutes, gain) = ctx.tuning.rules.regulation.talk;
    let today = world.today();
    let Some(c) = world
        .rules
        .complaints
        .iter_mut()
        .find(|c| c.id == id && c.resolved.is_none())
    else {
        return CommandOutcome::Rejected("no_open_complaint".into());
    };
    c.resolved = Some(today);
    world.rules.goodwill = clamp_0_100(world.rules.goodwill + gain);
    if let Some(host) = world.household.host.as_mut() {
        host.log_work(minutes, WorkKind::GuestContact, &ctx.tuning.household);
    }
    ctx.emit(SimEventKind::Rules(RulesEvent::ComplaintResolved(id)));
    CommandOutcome::Applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use sim_core::domain::guests::Channel;
    use sim_core::{Cents, Tuning};

    #[test]
    fn complaint_odds_grow_with_guests_and_lost_goodwill() {
        assert_eq!(complaint_p(0.002, 0, 10.0), 0.0);
        assert!((complaint_p(0.002, 2, 70.0) - 0.0024).abs() < 1e-12);
        assert!((complaint_p(0.002, 4, 20.0) - 0.0128).abs() < 1e-12);
        assert_eq!(complaint_p(0.002, 2, 120.0), 0.0);
        assert_eq!(complaint_p(f64::NAN, 2, 50.0), 0.0);
    }

    #[test]
    fn goodwill_drifts_to_baseline_and_wears_with_guests() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.rules.goodwill = 60.0;
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        daily(&mut w, &mut ctx, Day(0));
        assert!((w.rules.goodwill - 60.05).abs() < 1e-9);
        add_booking(
            &mut w,
            Day(1),
            vec![Cents::euros(90)],
            2,
            Channel::OwnWebsite,
        );
        w.rules.goodwill = 70.0;
        daily(&mut w, &mut ctx, Day(1));
        assert!((w.rules.goodwill - 69.96).abs() < 1e-9);
    }

    #[test]
    fn complaints_count_double_without_landlordship_and_lapse() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        open(&mut w, &mut ctx, "noise".into(), 2, Day(0));
        assert_eq!(w.rules.goodwill, 62.0);
        assert_eq!(w.rules.municipality, 58.0);
        w.rules.compliance.insert(ComplianceItem::GoodLandlordship);
        open(&mut w, &mut ctx, "parking".into(), 1, Day(5));
        assert_eq!(w.rules.goodwill, 60.0);
        assert_eq!(w.rules.municipality, 57.0);
        assert_eq!(w.rules.open_complaints(), 2);
        daily(&mut w, &mut ctx, Day(30));
        assert_eq!(w.rules.open_complaints(), 1, "the first lapsed");
    }

    #[test]
    fn talking_resolves_once_and_earns_goodwill() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        open(&mut w, &mut ctx, "noise".into(), 1, Day(0));
        let id = w.rules.complaints[0].id;
        let before = w.rules.goodwill;
        assert_eq!(talk(&mut w, &mut ctx, id), CommandOutcome::Applied);
        assert_eq!(w.rules.goodwill, before + 5.0);
        assert_eq!(w.rules.open_complaints(), 0);
        assert_eq!(w.household.host.as_ref().unwrap().hours_year, 0.5);
        assert_eq!(
            talk(&mut w, &mut ctx, id),
            CommandOutcome::Rejected("no_open_complaint".into())
        );
    }
}
