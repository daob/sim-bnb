//! Host energy, sleep, stress, days off and burnout.
//! GDD: "Operations" (Energy and stress), "Progression" (Doctor's orders).

use sim_core::domain::household::{HouseholdEvent, HouseholdTuning, MemberRole, Need};
use sim_core::rng::range_inclusive;
use sim_core::{Ctx, SimEventKind, StreamId, World};

/// Full sleep window in hours (23–07 → 8).
pub fn sleep_window_hours(t: &HouseholdTuning) -> f64 {
    let (from, to) = t.sleep_window;
    ((24 + to - from) % 24) as f64
}

/// 07:00: the host wakes. Sleep restores 9 energy per hour slept (the window minus hours
/// cut by late events), gives the small nightly stress relief, and each hour cut costs the
/// family Sleep. Resets the cut.
pub fn wake(world: &mut World, ctx: &mut Ctx) {
    let t = &ctx.tuning.household;
    let hh = &mut world.household;
    let window = sleep_window_hours(t);
    let cut = sim_core::math::clamp_finite(hh.sleep_cut_hours, 0.0, window, 0.0);
    hh.sleep_cut_hours = 0.0;
    if let Some(host) = hh.host.as_mut() {
        host.add_energy(t.energy_per_hour_sleep * (window - cut));
        host.add_stress(-t.stress_relief_per_night);
    }
    if cut > 0.0 {
        for m in hh.members.iter_mut().filter(|m| m.role != MemberRole::Host) {
            crate::needs::bump(m, Need::Sleep, -t.sleep_need_per_lost_hour * cut);
        }
    }
}

/// Day end: a planned day off relieves stress (−20), then the burnout rule: stress ≥ 90 at
/// the end of 3 days in a row takes the host out for 5–10 days (drawn on
/// `StreamId::Household`), starting tomorrow. While out, stress falls each day. A warning
/// goes out when stress first reaches the warning level.
pub fn day_end(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.household;
    let today = world.today();
    let hh = &mut world.household;
    let day_off = hh.days_off.contains(&today);
    hh.days_off.retain(|d| *d > today);
    let Some(host) = hh.host.as_mut() else {
        return;
    };
    if day_off {
        host.add_stress(-t.stress_day_off);
    }
    let (threshold, days) = t.burnout_threshold;
    if host.burned_out_on(today) {
        host.add_stress(-t.burnout_rest_per_day);
        host.high_stress_days = 0;
    } else if host.stress >= threshold {
        host.high_stress_days += 1;
        if host.high_stress_days >= days {
            let (lo, hi) = t.burnout_days;
            let n = range_inclusive(world.rng.stream(StreamId::Household), lo as i64, hi as i64);
            let until = today.plus(1 + n as u32);
            host.burnout_until = Some(until);
            host.burnouts.push(today);
            host.high_stress_days = 0;
            ctx.emit(SimEventKind::Household(HouseholdEvent::Burnout { until }));
        }
    } else {
        host.high_stress_days = 0;
    }
    let (warn, rearm) = t.stress_warning;
    if !hh.stress_warned && host.stress >= warn {
        hh.stress_warned = true;
        ctx.emit(SimEventKind::Household(HouseholdEvent::StressWarning));
    } else if hh.stress_warned && host.stress < warn - rearm {
        hh.stress_warned = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use sim_core::domain::household::WorkKind;
    use sim_core::{Day, Tuning};

    fn burnouts(ev: &[sim_core::SimEvent]) -> usize {
        ev.iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    SimEventKind::Household(HouseholdEvent::Burnout { .. })
                )
            })
            .count()
    }

    #[test]
    fn burnout_after_exactly_three_days_at_90() {
        let t = Tuning::default();
        let mut w = world(&t);
        for d in 0..2 {
            w.clock.now = Day(d).start();
            w.household.host.as_mut().unwrap().stress = 95.0;
            assert_eq!(burnouts(&run(&mut w, &t, day_end)), 0, "day {d}");
            assert_eq!(w.household.host.as_ref().unwrap().high_stress_days, d + 1);
        }
        w.clock.now = Day(2).start();
        w.household.host.as_mut().unwrap().stress = 90.0;
        assert_eq!(burnouts(&run(&mut w, &t, day_end)), 1);
        let h = w.household.host.as_ref().unwrap();
        let until = h.burnout_until.unwrap();
        // Out for 5–10 days from tomorrow.
        assert!((Day(8)..=Day(13)).contains(&until), "{until:?}");
        assert!(h.burned_out_on(Day(3)));
        assert!(w.household.host_off_on(Day(7)));
        assert_eq!(h.burnouts, vec![Day(2)]);
    }

    #[test]
    fn a_day_under_90_resets_the_count() {
        let t = Tuning::default();
        let mut w = world(&t);
        for (d, s) in [95.0, 95.0, 89.0, 95.0, 95.0].into_iter().enumerate() {
            w.clock.now = Day(d as u32).start();
            w.household.host.as_mut().unwrap().stress = s;
            assert_eq!(burnouts(&run(&mut w, &t, day_end)), 0);
        }
        assert_eq!(w.household.host.as_ref().unwrap().high_stress_days, 2);
    }

    #[test]
    fn burnout_length_is_5_to_10_days_over_seeds() {
        let t = Tuning::default();
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let mut w = world(&t);
            w.rng = sim_core::RngStreams::new(seed);
            w.household.host.as_mut().unwrap().high_stress_days = 2;
            w.household.host.as_mut().unwrap().stress = 100.0;
            run(&mut w, &t, day_end);
            let until = w.household.host.as_ref().unwrap().burnout_until.unwrap();
            seen.insert(until.0 - 1);
        }
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            (5..=10).collect::<Vec<_>>()
        );
    }

    #[test]
    fn day_off_relieves_stress_and_burnout_rests() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().stress = 50.0;
        w.household.days_off.insert(Day(0));
        assert!(w.household.host_off_on(Day(0)));
        run(&mut w, &t, day_end);
        assert_eq!(w.household.host.as_ref().unwrap().stress, 30.0);
        assert!(w.household.days_off.is_empty());
        w.household.host.as_mut().unwrap().burnout_until = Some(Day(5));
        w.clock.now = Day(1).start();
        run(&mut w, &t, day_end);
        assert_eq!(w.household.host.as_ref().unwrap().stress, 20.0);
    }

    #[test]
    fn stress_warning_once_until_it_falls() {
        let t = Tuning::default();
        let mut w = world(&t);
        let warns = |ev: &[sim_core::SimEvent]| {
            ev.iter()
                .filter(|e| {
                    matches!(
                        e.kind,
                        SimEventKind::Household(HouseholdEvent::StressWarning)
                    )
                })
                .count()
        };
        w.household.host.as_mut().unwrap().stress = 80.0;
        assert_eq!(warns(&run(&mut w, &t, day_end)), 1);
        assert_eq!(warns(&run(&mut w, &t, day_end)), 0);
        w.household.host.as_mut().unwrap().stress = 60.0;
        run(&mut w, &t, day_end);
        w.household.host.as_mut().unwrap().stress = 80.0;
        assert_eq!(warns(&run(&mut w, &t, day_end)), 1);
    }

    #[test]
    fn sleep_restores_9_per_hour_minus_cuts() {
        let t = Tuning::default();
        let mut w = world(&t);
        assert_eq!(sleep_window_hours(&t.household), 8.0);
        w.household.host.as_mut().unwrap().energy = 10.0;
        w.household.host.as_mut().unwrap().stress = 20.0;
        w.household.cut_sleep(2.0);
        run(&mut w, &t, wake);
        let h = w.household.host.as_ref().unwrap();
        // 6 hours × 9 = 54.
        assert_eq!(h.energy, 64.0);
        assert_eq!(h.stress, 19.0);
        assert_eq!(w.household.sleep_cut_hours, 0.0);
        // Family loses 5 Sleep per lost hour.
        assert_eq!(need(&w, MemberRole::Partner, Need::Sleep), 60.0);
    }

    #[test]
    fn log_work_drains_energy_and_adds_tired_stress() {
        let t = Tuning::default();
        let mut w = world(&t);
        let h = w.household.host.as_mut().unwrap();
        h.energy = 100.0;
        h.log_work(120, WorkKind::Physical, &t.household);
        assert_eq!(h.energy, 80.0);
        assert_eq!(h.stress, 10.0);
        assert_eq!((h.hours_week, h.hours_year), (2.0, 2.0));
        h.energy = 20.0;
        h.log_work(60, WorkKind::Admin, &t.household);
        // Tired: +2 stress per hour.
        assert_eq!((h.energy, h.stress), (15.0, 12.0));
        h.log_work(60, WorkKind::GuestContact, &t.household);
        assert_eq!(h.energy, 9.0);
    }
}
