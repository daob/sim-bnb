//! Willingness to pay and the price quote (GDD "Demand and booking model", "Will they book?").
//!
//! WTP ~ LogNormal(ln(P_ref,seg · q · (1 + 0.06 (r − 8)) · E^0.5), 0.2). A request books if
//! the average quoted nightly price ≤ WTP × policy acceptance × channel acceptance.

use rand_core::RngCore;
use sim_core::domain::guests::{CancellationPolicy, Channel, DemandTuning, RoomPricing, Segment};
use sim_core::math::clamp_finite;
use sim_core::rng::lognormal;
use sim_core::time::Clock;
use sim_core::{Cents, Day, Weekday};

/// Median WTP per night in cents: P_ref · q · (1 + 0.06 (r − 8)) · √E, r clamped 6–10.
pub fn wtp_median(t: &DemandTuning, seg: Segment, q: f64, rating: f64, e: f64) -> f64 {
    let p_ref = t.p_ref[seg.index()].0 as f64;
    let r = crate::rate::clamp_rating(rating, t);
    let m = p_ref * q * (1.0 + t.wtp_rating_slope * (r - 8.0)) * e.max(0.0).sqrt();
    clamp_finite(m, 1.0, f64::MAX, p_ref)
}

/// Draw a guest's WTP per night in cents.
pub fn sample_wtp(rng: &mut impl RngCore, t: &DemandTuning, median: f64) -> f64 {
    let x = lognormal(rng, sim_core::math::ln(median.max(1.0)), t.wtp_sigma);
    clamp_finite(x, 0.0, f64::MAX, median)
}

/// Combined acceptance multiplier: cancellation policy × channel (GDD tables).
pub fn acceptance_mult(t: &DemandTuning, policy: CancellationPolicy, channel: Channel) -> f64 {
    let p = t.policies.get(policy.index()).map_or(1.0, |p| p.0);
    let c = t
        .channels
        .iter()
        .find(|c| c.channel == channel)
        .map_or(1.0, |c| c.acceptance_mult);
    p * c
}

/// The price threshold a request is judged against: WTP × acceptance, rounded to cents.
pub fn effective_wtp(wtp_cents: f64, acceptance: f64) -> Cents {
    let x = clamp_finite(wtp_cents * acceptance, 0.0, 1e12, 0.0);
    Cents(x.round() as i64)
}

/// Price of the night starting `night`: the weekend price on Friday and Saturday nights
/// if one is set, otherwise the nightly price.
pub fn night_price(pricing: &RoomPricing, clock: &Clock, night: Day) -> Cents {
    match (clock.date_of(night).weekday(), pricing.weekend) {
        (Weekday::Fri | Weekday::Sat, Some(w)) => w,
        _ => pricing.nightly,
    }
}

/// One price per night, index 0 = the arrival night.
pub fn quote(pricing: &RoomPricing, clock: &Clock, arrival: Day, nights: u32) -> Vec<Cents> {
    (0..nights)
        .map(|i| night_price(pricing, clock, arrival.plus(i)))
        .collect()
}

/// Average of a quote (integer cents, rounded down), the number compared to WTP.
pub fn average(prices: &[Cents]) -> Cents {
    if prices.is_empty() {
        Cents::ZERO
    } else {
        Cents(prices.iter().map(|p| p.0).sum::<i64>() / prices.len() as i64)
    }
}

/// True if a guest with this effective WTP books at this average price.
pub fn would_book(avg: Cents, effective: Cents) -> bool {
    avg <= effective
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand_chacha::ChaCha8Rng;
    use rand_core::SeedableRng;
    use sim_core::Date;

    #[test]
    fn median_follows_formula() {
        let t = DemandTuning::default();
        assert!((wtp_median(&t, Segment::Standard, 1.0, 8.0, 1.0) - 10_500.0).abs() < 1e-6);
        assert!((wtp_median(&t, Segment::Budget, 1.0, 8.0, 1.0) - 7_500.0).abs() < 1e-6);
        // Comfort, q 1.2, rating 9, concert ×2.5: 140 · 1.2 · 1.06 · √2.5.
        let m = wtp_median(&t, Segment::Comfort, 1.2, 9.0, 2.5);
        assert!((m - 14_000.0 * 1.2 * 1.06 * 2.5f64.sqrt()).abs() < 1e-6);
        // A ×2.5 night supports about +58%.
        let up = wtp_median(&t, Segment::Standard, 1.0, 8.0, 2.5) / 10_500.0;
        assert!((up - 1.58).abs() < 0.01);
        // Rating is clamped to 6–10.
        assert_eq!(
            wtp_median(&t, Segment::Standard, 1.0, 2.0, 1.0),
            wtp_median(&t, Segment::Standard, 1.0, 6.0, 1.0)
        );
    }

    #[test]
    fn sampled_median_and_spread() {
        let t = DemandTuning::default();
        let mut r = ChaCha8Rng::seed_from_u64(1);
        let mut xs: Vec<f64> = (0..20_001)
            .map(|_| sample_wtp(&mut r, &t, 10_500.0))
            .collect();
        xs.sort_by(f64::total_cmp);
        let med = xs[10_000];
        assert!((med / 10_500.0 - 1.0).abs() < 0.01, "median {med}");
        // Log-sd 0.2: the 84th percentile is about e^0.2 = 1.22 × the median.
        let p84 = xs[16_827] / med;
        assert!((p84 - 1.2214).abs() < 0.02, "p84 ratio {p84}");
    }

    #[test]
    fn acceptance_multipliers() {
        let t = DemandTuning::default();
        let a = |p, c| acceptance_mult(&t, p, c);
        assert!((a(CancellationPolicy::Moderate, Channel::PlatformA) - 1.0).abs() < 1e-12);
        assert!((a(CancellationPolicy::Flexible, Channel::PlatformA) - 1.1).abs() < 1e-12);
        assert!((a(CancellationPolicy::Strict, Channel::PlatformB) - 0.85 * 0.9).abs() < 1e-12);
        assert_eq!(effective_wtp(10_000.0, 1.1), Cents(11_000));
    }

    #[test]
    fn quote_uses_weekend_price_on_fri_and_sat() {
        let clock = Clock::new(Date::GAME_START); // Day 0 is Friday 1 January 2027.
        let p = RoomPricing {
            nightly: Cents::euros(105),
            weekend: Some(Cents::euros(125)),
            min_stay: 1,
            open: true,
        };
        let q = quote(&p, &clock, Day(0), 4); // Fri, Sat, Sun, Mon.
        let e = Cents::euros;
        assert_eq!(q, vec![e(125), e(125), e(105), e(105)]);
        assert_eq!(average(&q), e(115));
        let flat = RoomPricing { weekend: None, ..p };
        assert_eq!(quote(&flat, &clock, Day(0), 2), vec![e(105), e(105)]);
        assert!(would_book(e(115), e(115)));
        assert!(!would_book(e(115), Cents(11_499)));
    }
}
