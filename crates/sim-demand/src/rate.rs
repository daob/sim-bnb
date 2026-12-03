//! The request rate Λ(d) (GDD "Demand and booking model", "Request rate").
//!
//! Λ(d) = 1.1 · S_month · W_weekday · E_event · V_channels · (1 + 0.12 (r − 8)) per open,
//! bookable room, times any active `events.demand_mods`.
//!
//! The night `d` sets S, W and E: Λ(d) is the number of requests whose first night is `d`.
//! The generation day sets V (listings and the new-listing boost), the rating r and the
//! event modifiers, because those describe how visible the listing is right now.

use sim_core::domain::guests::{Channel, DemandState, DemandTuning};
use sim_core::math::clamp_finite;
use sim_core::{Day, World};

/// Rating clamped to the tuning range (GDD: 6–10).
pub fn clamp_rating(r: f64, t: &DemandTuning) -> f64 {
    clamp_finite(r, t.rating_range.0, t.rating_range.1, 8.0)
}

/// Rating factor in Λ: 1 + 0.12 (r − 8), r clamped 6–10.
pub fn rating_factor(r: f64, t: &DemandTuning) -> f64 {
    1.0 + t.rating_slope * (clamp_rating(r, t) - 8.0)
}

/// Combined visibility V = 1 − ∏(1 − V_i). Each V_i is clamped to 0–1.
pub fn combined_visibility(vs: impl IntoIterator<Item = f64>) -> f64 {
    1.0 - vs
        .into_iter()
        .map(|v| 1.0 - v.clamp(0.0, 1.0))
        .product::<f64>()
}

/// Visibility of one channel on `today`, 0 if not listed. Platform A gets the new-listing
/// boost (×1.3) for the first 30 days after it was first listed (still capped at 1).
/// The own website uses `DemandState::website_visibility`.
pub fn channel_visibility(state: &DemandState, t: &DemandTuning, ch: Channel, today: Day) -> f64 {
    let Some(listing) = state.channels.get(&ch).filter(|l| l.listed) else {
        return 0.0;
    };
    let base = match ch {
        Channel::OwnWebsite => state.website_visibility,
        _ => t
            .channels
            .iter()
            .find(|c| c.channel == ch)
            .map_or(0.0, |c| c.visibility),
    };
    let boosted = ch == Channel::PlatformA
        && listing
            .since
            .is_some_and(|s| today >= s && s.days_until(today) < t.new_listing_days as i64);
    let v = if boosted {
        base * t.new_listing_boost
    } else {
        base
    };
    v.clamp(0.0, 1.0)
}

/// Visibility per listed channel (in channel order), zeros left out.
pub fn listed_visibilities(
    state: &DemandState,
    t: &DemandTuning,
    today: Day,
) -> Vec<(Channel, f64)> {
    state
        .channels
        .keys()
        .map(|&ch| (ch, channel_visibility(state, t, ch, today)))
        .filter(|(_, v)| *v > 0.0)
        .collect()
}

/// The night part of Λ: S_month · W_weekday · E_event for the night starting `night`.
pub fn night_mult(world: &World, t: &DemandTuning, night: Day) -> f64 {
    let date = world.clock.date_of(night);
    let s = t.month_mult[(date.month as usize - 1).min(11)];
    let w = t.weekday_mult[date.weekday().index()];
    s * w * world.calendar.event_mult(night)
}

/// The generation-day part of Λ: 1.1 · V · rating factor · event modifiers.
pub fn day_factor(world: &World, t: &DemandTuning, today: Day) -> f64 {
    let v = combined_visibility(
        listed_visibilities(&world.demand, t, today)
            .into_iter()
            .map(|(_, v)| v),
    );
    let instant = if world.demand.instant_book.enabled {
        t.instant_book_visibility
    } else {
        1.0
    };
    t.base_rate * v * rating_factor(world.stay.rating, t) * events_factor(world, today) * instant
}

/// The event-deck demand modifiers active on `today`, from the shared
/// `EventsState::demand_mult` (EVT-1 only pushes finite, positive multipliers; a
/// non-finite product falls back to 1 so Λ stays finite).
fn events_factor(world: &World, today: Day) -> f64 {
    let m = world.events.demand_mult(today);
    clamp_finite(m, 0.0, f64::MAX, 1.0)
}

/// Λ for one open, bookable room: expected requests generated on `today` whose first
/// night is `night`, summed over all lead times, i.e. the full GDD formula.
pub fn lambda(world: &World, t: &DemandTuning, today: Day, night: Day) -> f64 {
    day_factor(world, t, today) * night_mult(world, t, night)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::calendar::MarketEvent;
    use sim_core::domain::guests::ChannelListing;
    use sim_core::{Date, NewGameConfig, Tuning};

    fn world() -> World {
        World::new(NewGameConfig::default(), &Tuning::default())
    }

    fn list(w: &mut World, ch: Channel, since: u32) {
        w.demand.channels.insert(
            ch,
            ChannelListing {
                listed: true,
                since: Some(Day(since)),
            },
        );
    }

    #[test]
    fn v_combination() {
        assert_eq!(combined_visibility([]), 0.0);
        assert!((combined_visibility([1.0, 0.7]) - 1.0).abs() < 1e-12);
        // A second platform adds less than the first.
        let one = combined_visibility([0.7]);
        let two = combined_visibility([0.7, 0.5]);
        assert!((two - 0.85).abs() < 1e-12);
        assert!(two - one < one);
        assert!((combined_visibility([0.05, 0.6]) - 0.62).abs() < 1e-12);
        assert_eq!(combined_visibility([2.0]), 1.0);
    }

    #[test]
    fn rating_factor_clamps() {
        let t = DemandTuning::default();
        assert!((rating_factor(8.0, &t) - 1.0).abs() < 1e-12);
        assert!((rating_factor(9.0, &t) - 1.12).abs() < 1e-12);
        assert!((rating_factor(12.0, &t) - 1.24).abs() < 1e-12);
        assert!((rating_factor(3.0, &t) - 0.76).abs() < 1e-12);
        assert!((rating_factor(f64::NAN, &t) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn new_listing_boost_lasts_30_days() {
        let t = DemandTuning::default();
        let mut w = world();
        list(&mut w, Channel::PlatformB, 0);
        // Platform B gets no boost.
        assert!(
            (channel_visibility(&w.demand, &t, Channel::PlatformB, Day(0)) - 0.7).abs() < 1e-12
        );
        let mut w = world();
        w.demand.channels.insert(
            Channel::PlatformA,
            ChannelListing {
                listed: true,
                since: Some(Day(10)),
            },
        );
        // V_A is 1.0; boosted it is capped at 1, so check the boost through a lower V.
        let mut t2 = t.clone();
        t2.channels[0].visibility = 0.5;
        assert!(
            (channel_visibility(&w.demand, &t2, Channel::PlatformA, Day(10)) - 0.65).abs() < 1e-12
        );
        assert!(
            (channel_visibility(&w.demand, &t2, Channel::PlatformA, Day(39)) - 0.65).abs() < 1e-12
        );
        assert!(
            (channel_visibility(&w.demand, &t2, Channel::PlatformA, Day(40)) - 0.5).abs() < 1e-12
        );
        w.demand
            .channels
            .get_mut(&Channel::PlatformA)
            .unwrap()
            .listed = false;
        assert_eq!(
            channel_visibility(&w.demand, &t2, Channel::PlatformA, Day(40)),
            0.0
        );
    }

    #[test]
    fn website_uses_state_visibility() {
        let t = DemandTuning::default();
        let mut w = world();
        list(&mut w, Channel::OwnWebsite, 0);
        w.demand.website_visibility = 0.27;
        assert!(
            (channel_visibility(&w.demand, &t, Channel::OwnWebsite, Day(3)) - 0.27).abs() < 1e-12
        );
    }

    #[test]
    fn lambda_matches_formula() {
        let t = DemandTuning::default();
        let mut w = world();
        // Nothing listed: no demand.
        assert_eq!(lambda(&w, &t, Day(0), Day(0)), 0.0);
        list(&mut w, Channel::PlatformA, 0);
        w.stay.rating = 8.0;
        // 2027-01-01 is a Friday in January: 1.1 · 0.55 · 1.25 · 1 · 1 · 1.
        assert!((lambda(&w, &t, Day(0), Day(0)) - 1.1 * 0.55 * 1.25).abs() < 1e-12);
        // A Monday in July (2027-07-05), rating 9, a concert (×2.5), a ×0.8 modifier.
        let july = w.clock.day_of(Date::new(2027, 7, 5)).unwrap();
        w.stay.rating = 9.0;
        w.calendar.market.push((
            july,
            MarketEvent {
                key: "arena_concert".into(),
                demand_mult: 2.5,
            },
        ));
        w.events.demand_mods.push((0.8, Day(100)));
        let expect = 1.1 * 1.30 * 0.8 * 2.5 * 1.0 * 1.12 * 0.8;
        assert!((lambda(&w, &t, Day(100), july) - expect).abs() < 1e-12);
        // The modifier has ended the day after its last day.
        assert!((lambda(&w, &t, Day(101), july) - expect / 0.8).abs() < 1e-12);
    }

    #[test]
    fn july_is_about_2_4_times_january() {
        let t = DemandTuning::default();
        let mut w = world();
        list(&mut w, Channel::PlatformA, 0);
        let month_sum = |w: &World, m: u32| -> f64 {
            (1..=31)
                .map(|d| {
                    lambda(
                        w,
                        &t,
                        Day(60),
                        w.clock.day_of(Date::new(2027, m, d)).unwrap(),
                    )
                })
                .sum()
        };
        let ratio = month_sum(&w, 7) / month_sum(&w, 1);
        assert!((2.2..2.6).contains(&ratio), "July/January {ratio}");
    }
}
