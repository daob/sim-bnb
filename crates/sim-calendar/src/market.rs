//! The yearly market-event calendar (GDD "Demand and booking model", Events E).
//!
//! For each calendar year the calendar holds:
//!
//! * the fixed-date events from [`CalendarTuning::market_events`] (King's Day ×2.0, ADE ×1.8,
//!   Pride ×1.5, Christmas markets ×1.2, New Year's Eve ×2.0), one entry per night;
//! * seeded ArenA / Ziggo Dome concert nights (×2.5): per month a Poisson number with mean
//!   [`CalendarTuning::concert_nights_per_month`], on distinct nights that do not already
//!   carry a big fixed event (multiplier ≥ [`CalendarTuning::concert_avoid_mult`]).
//!
//! Nights before the game's start date are left out.

use rand_core::RngCore;
use sim_core::domain::calendar::{CalendarState, CalendarTuning, MarketEvent};
use sim_core::rng::{poisson, range_inclusive};
use sim_core::time::{Clock, Date, Day, days_in_month};

/// Market key of a rolled concert night.
pub const CONCERT_KEY: &str = "arena_concert";

/// Add the fixed-date events and rolled concerts of `year` to `cal.market` (kept sorted by
/// day; events on the same day keep insertion order).
pub fn fill_year(
    rng: &mut impl RngCore,
    t: &CalendarTuning,
    clock: &Clock,
    cal: &mut CalendarState,
    year: i32,
) {
    for spec in &t.market_events {
        if !(1..=12).contains(&spec.month) || spec.day < 1 {
            continue;
        }
        if spec.day > days_in_month(year, spec.month) {
            continue;
        }
        let first = Date::new(year, spec.month, spec.day);
        for n in 0..spec.nights {
            if let Some(day) = clock.day_of(first.add_days(n as i64)) {
                cal.market.push((
                    day,
                    MarketEvent {
                        key: spec.key.clone(),
                        demand_mult: spec.demand_mult,
                    },
                ));
            }
        }
    }

    for month in 1..=12u32 {
        let lambda = t.concert_nights_per_month[(month - 1) as usize];
        let wanted = poisson(rng, lambda.max(0.0));
        let mut free: Vec<Day> = (1..=days_in_month(year, month))
            .filter_map(|d| clock.day_of(Date::new(year, month, d)))
            .filter(|&day| {
                cal.events_on(day)
                    .all(|e| e.key != CONCERT_KEY && e.demand_mult < t.concert_avoid_mult)
            })
            .collect();
        for _ in 0..wanted {
            if free.is_empty() {
                break;
            }
            let i = range_inclusive(rng, 0, free.len() as i64 - 1) as usize;
            let day = free.remove(i);
            cal.market.push((
                day,
                MarketEvent {
                    key: CONCERT_KEY.into(),
                    demand_mult: t.concert_mult,
                },
            ));
        }
    }

    // Stable sort: same-day events keep the order they were added in.
    cal.market.sort_by_key(|(d, _)| *d);
    cal.market_filled_through = cal.market_filled_through.max(year);
}

/// Make sure every year up to and including `through_year` is filled, starting with the year
/// after the last filled one (or `from_year` if none is).
pub fn ensure_filled(
    rng: &mut impl RngCore,
    t: &CalendarTuning,
    clock: &Clock,
    cal: &mut CalendarState,
    from_year: i32,
    through_year: i32,
) {
    let mut year = if cal.market_filled_through == 0 {
        from_year
    } else {
        cal.market_filled_through + 1
    };
    while year <= through_year {
        fill_year(rng, t, clock, cal, year);
        year += 1;
    }
}

/// Drop market entries for days before `today`.
pub fn prune_before(cal: &mut CalendarState, today: Day) {
    cal.market.retain(|(d, _)| *d >= today);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{RngStreams, StreamId};

    fn filled(seed: u64, year: i32) -> (Clock, CalendarState) {
        let t = CalendarTuning::default();
        let clock = Clock::new(Date::GAME_START);
        let mut cal = CalendarState::default();
        let mut rng = RngStreams::new(seed);
        fill_year(rng.stream(StreamId::Calendar), &t, &clock, &mut cal, year);
        (clock, cal)
    }

    #[test]
    fn kings_day_2027_is_two() {
        let (clock, cal) = filled(1, 2027);
        let kd = clock.day_of(Date::new(2027, 4, 27)).unwrap();
        assert_eq!(cal.event_mult(kd), 2.0);
        assert!(cal.events_on(kd).any(|e| e.key == "kings_day"));
        // King's Night, the evening before, is also a ×2.0 night.
        assert_eq!(cal.event_mult(Day(kd.0 - 1)), 2.0);
        assert!(cal.events_on(kd.plus(1)).all(|e| e.key != "kings_day"));
    }

    #[test]
    fn ade_nights_are_one_point_eight() {
        for seed in 0..50 {
            let (clock, cal) = filled(seed, 2027);
            let ade: Vec<Day> = cal
                .market
                .iter()
                .filter(|(_, e)| e.key == "ade")
                .map(|(d, _)| *d)
                .collect();
            assert_eq!(ade.len(), 5);
            for d in ade {
                assert_eq!(clock.date_of(d).month, 10);
                assert_eq!(cal.event_mult(d), 1.8, "seed {seed}");
            }
        }
    }

    #[test]
    fn concerts_avoid_big_fixed_events_and_each_other() {
        let t = CalendarTuning::default();
        for seed in 0..50 {
            let (_, cal) = filled(seed, 2027);
            let concerts: Vec<Day> = cal
                .market
                .iter()
                .filter(|(_, e)| e.key == CONCERT_KEY)
                .map(|(d, _)| *d)
                .collect();
            let mut dedup = concerts.clone();
            dedup.dedup();
            assert_eq!(dedup.len(), concerts.len(), "two concerts on one night");
            for d in concerts {
                assert!(
                    cal.events_on(d)
                        .filter(|e| e.key != CONCERT_KEY)
                        .all(|e| e.demand_mult < t.concert_avoid_mult)
                );
                assert_eq!(cal.event_mult(d), t.concert_mult);
            }
        }
    }

    #[test]
    fn concert_count_matches_tuning() {
        let t = CalendarTuning::default();
        let expected: f64 = t.concert_nights_per_month.iter().sum();
        let years = 200;
        let total: usize = (0..years)
            .map(|s| {
                filled(s, 2027)
                    .1
                    .market
                    .iter()
                    .filter(|(_, e)| e.key == CONCERT_KEY)
                    .count()
            })
            .sum();
        let mean = total as f64 / years as f64;
        assert!((mean - expected).abs() < 1.5, "mean {mean} vs {expected}");
    }

    #[test]
    fn market_is_sorted_and_skips_days_before_start() {
        let t = CalendarTuning::default();
        let clock = Clock::new(Date::new(2027, 6, 1));
        let mut cal = CalendarState::default();
        let mut rng = RngStreams::new(3);
        ensure_filled(
            rng.stream(StreamId::Calendar),
            &t,
            &clock,
            &mut cal,
            2027,
            2028,
        );
        assert_eq!(cal.market_filled_through, 2028);
        assert!(cal.market.windows(2).all(|w| w[0].0 <= w[1].0));
        let kd_2027 = cal
            .market
            .iter()
            .filter(|(d, e)| e.key == "kings_day" && clock.date_of(*d).year == 2027)
            .count();
        assert_eq!(kd_2027, 0);
        let kd_2028 = cal
            .market
            .iter()
            .filter(|(d, e)| e.key == "kings_day" && clock.date_of(*d).year == 2028)
            .count();
        assert_eq!(kd_2028, 2);
        // Filling again is a no-op.
        let before = cal.market.len();
        ensure_filled(
            rng.stream(StreamId::Calendar),
            &t,
            &clock,
            &mut cal,
            2027,
            2028,
        );
        assert_eq!(cal.market.len(), before);
        prune_before(&mut cal, Day(400));
        assert!(cal.market.iter().all(|(d, _)| *d >= Day(400)));
    }

    #[test]
    fn invalid_spec_dates_are_skipped() {
        let mut t = CalendarTuning::default();
        t.market_events[0].month = 2;
        t.market_events[0].day = 30;
        let clock = Clock::new(Date::GAME_START);
        let mut cal = CalendarState::default();
        let mut rng = RngStreams::new(1);
        fill_year(rng.stream(StreamId::Calendar), &t, &clock, &mut cal, 2027);
        assert!(!cal.market.iter().any(|(_, e)| e.key == "kings_day"));
    }
}
