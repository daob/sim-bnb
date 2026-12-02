//! Guest generation: archetype mix, traits, special needs, wishlists, names
//! (GDD "Guests, satisfaction and reviews": archetypes, attraction wishlists).
//!
//! Archetype and stay shape are drawn on `StreamId::Demand` (they decide whether a request
//! exists); the guest's personal details are drawn on `StreamId::Guests` only for requests
//! that pass, so a change in the guest model does not reshuffle demand.

use rand_core::RngCore;
use sim_core::Date;
use sim_core::domain::guests::{
    Archetype, Attraction, DemandTuning, Guest, GuestTraits, Lang, Segment,
};
use sim_core::ids::GuestId;
use sim_core::rng::{chance, range_inclusive, unit, weighted_index};

/// Archetype weights for a request whose first night has event multiplier `e`, in
/// [`DemandTuning::archetypes`] order. Event-goers are weighted up by E^k on event nights
/// and the weights are renormalised to the base total, so E only changes the mix here
/// (Λ already carries E).
pub fn archetype_weights(t: &DemandTuning, e: f64) -> Vec<f64> {
    let base_total: f64 = t.archetypes.iter().map(|a| a.share.max(0.0)).sum();
    let boost = sim_core::math::pow(e.max(1.0), t.event_goer_event_exp);
    let raw: Vec<f64> = t
        .archetypes
        .iter()
        .map(|a| {
            let s = a.share.max(0.0);
            if a.archetype == Archetype::EventGoer {
                s * boost
            } else {
                s
            }
        })
        .collect();
    let total: f64 = raw.iter().sum();
    if total <= 0.0 {
        return raw;
    }
    raw.iter().map(|w| w * base_total / total).collect()
}

/// True if `date` is in Keukenhof season (GDD: mid-March to mid-May).
pub fn in_keukenhof_season(t: &DemandTuning, date: Date) -> bool {
    let md = (date.month, date.day);
    md >= t.keukenhof_season.0 && md <= t.keukenhof_season.1
}

/// Wishlist weights for an archetype arriving on `arrival`, in [`Attraction::ALL`] order.
/// Keukenhof gets weight 0 outside its season.
pub fn wishlist_weights(t: &DemandTuning, archetype: Archetype, arrival: Date) -> [f64; 8] {
    let mut w = t
        .wishlist_weights
        .iter()
        .find(|(a, _)| *a == archetype)
        .map_or([1.0; 8], |(_, w)| *w);
    if !in_keukenhof_season(t, arrival) {
        w[Attraction::Keukenhof as usize] = 0.0;
    }
    w
}

/// Draw one to three distinct wishlist attractions.
pub fn draw_wishlist(
    rng: &mut impl RngCore,
    t: &DemandTuning,
    archetype: Archetype,
    arrival: Date,
) -> Vec<Attraction> {
    let mut w = wishlist_weights(t, archetype, arrival);
    let n = range_inclusive(rng, t.wishlist_len.0 as i64, t.wishlist_len.1 as i64);
    let mut out = Vec::new();
    for _ in 0..n {
        match weighted_index(rng, &w) {
            Some(i) => {
                out.push(Attraction::ALL[i]);
                w[i] = 0.0;
            }
            None => break,
        }
    }
    out
}

/// Everything about a guest that the request step already fixed.
#[derive(Debug, Clone, Copy)]
pub struct GuestSeed {
    /// Id to give the guest.
    pub id: GuestId,
    /// Archetype.
    pub archetype: Archetype,
    /// Segment.
    pub segment: Segment,
    /// Party size.
    pub party: u8,
    /// Date of the first night (for seasonal wishes).
    pub arrival: Date,
}

/// Draw a guest's personal details on the guest stream.
pub fn draw_guest(rng: &mut impl RngCore, t: &DemandTuning, seed: GuestSeed) -> Guest {
    let lang = weighted_index(rng, &t.lang_shares).map_or(Lang::En, |i| Lang::ALL[i]);
    let names = sim_content::names::first_names(lang);
    let first_name = if names.is_empty() {
        String::new()
    } else {
        names[range_inclusive(rng, 0, names.len() as i64 - 1) as usize].to_string()
    };
    let traits = GuestTraits {
        chattiness: unit(rng),
        tidiness: unit(rng),
        noise: unit(rng),
        pickiness: unit(rng),
        review_habit: unit(rng),
    };
    let mut need = None;
    for (n, p) in &t.need_chances {
        // Always draw every roll so the stream position does not depend on the outcome.
        if chance(rng, *p) && need.is_none() {
            need = Some(*n);
        }
    }
    let difficult = chance(rng, t.difficult_share);
    let wishlist = draw_wishlist(rng, t, seed.archetype, seed.arrival);
    Guest {
        id: seed.id,
        first_name,
        archetype: seed.archetype,
        segment: seed.segment,
        lang,
        party: seed.party,
        traits,
        need,
        wishlist,
        wishlist_known: false,
        difficult,
        repeat_of: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand_chacha::ChaCha8Rng;
    use rand_core::SeedableRng;

    #[test]
    fn event_nights_shift_the_mix_to_event_goers() {
        let t = DemandTuning::default();
        let plain = archetype_weights(&t, 1.0);
        let event = archetype_weights(&t, 2.5);
        let eg = t
            .archetypes
            .iter()
            .position(|a| a.archetype == Archetype::EventGoer)
            .unwrap();
        assert!((plain[eg] - 0.14).abs() < 1e-12);
        assert!(event[eg] > 0.25, "event-goer share {}", event[eg]);
        let sum = |v: &[f64]| v.iter().sum::<f64>();
        assert!((sum(&plain) - sum(&event)).abs() < 1e-12);
    }

    #[test]
    fn keukenhof_only_in_season() {
        let t = DemandTuning::default();
        assert!(!in_keukenhof_season(&t, Date::new(2027, 3, 14)));
        assert!(in_keukenhof_season(&t, Date::new(2027, 3, 15)));
        assert!(in_keukenhof_season(&t, Date::new(2027, 5, 15)));
        assert!(!in_keukenhof_season(&t, Date::new(2027, 5, 16)));
        let mut r = ChaCha8Rng::seed_from_u64(3);
        let mut seen_in_april = false;
        for _ in 0..2000 {
            let jul = draw_wishlist(&mut r, &t, Archetype::CitySightseer, Date::new(2027, 7, 1));
            assert!(!jul.contains(&Attraction::Keukenhof));
            let apr = draw_wishlist(&mut r, &t, Archetype::CitySightseer, Date::new(2027, 4, 20));
            seen_in_april |= apr.contains(&Attraction::Keukenhof);
        }
        assert!(seen_in_april);
    }

    #[test]
    fn wishlist_has_one_to_three_distinct_items() {
        let t = DemandTuning::default();
        let mut r = ChaCha8Rng::seed_from_u64(9);
        for a in Archetype::ALL {
            for _ in 0..300 {
                let w = draw_wishlist(&mut r, &t, a, Date::new(2027, 4, 1));
                assert!((1..=3).contains(&w.len()));
                let mut d = w.clone();
                d.sort();
                d.dedup();
                assert_eq!(d.len(), w.len());
            }
        }
    }

    #[test]
    fn guests_are_plausible_and_deterministic() {
        let t = DemandTuning::default();
        let seed = GuestSeed {
            id: GuestId(1),
            archetype: Archetype::Business,
            segment: Segment::Standard,
            party: 1,
            arrival: Date::new(2027, 6, 1),
        };
        let a = draw_guest(&mut ChaCha8Rng::seed_from_u64(5), &t, seed);
        let b = draw_guest(&mut ChaCha8Rng::seed_from_u64(5), &t, seed);
        assert_eq!(a, b);
        assert!(sim_content::names::first_names(a.lang).contains(&a.first_name.as_str()));
        let mut r = ChaCha8Rng::seed_from_u64(11);
        let n = 20_000;
        let mut difficult = 0;
        let mut needs = 0;
        for _ in 0..n {
            let g = draw_guest(&mut r, &t, seed);
            let tr = &g.traits;
            for x in [
                tr.chattiness,
                tr.tidiness,
                tr.noise,
                tr.pickiness,
                tr.review_habit,
            ] {
                assert!((0.0..1.0).contains(&x));
            }
            difficult += g.difficult as u32;
            needs += g.need.is_some() as u32;
        }
        let d = difficult as f64 / n as f64;
        assert!((0.02..0.04).contains(&d), "difficult share {d}");
        assert!(needs > 0);
    }
}
