//! The stay score and review tags (GDD "Stay score").
//!
//! `Score = Σ w_f q_f + Σ delights − Σ incidents + ε`, `ε ~ N(0, 0.3 + 0.4 · pickiness)`.
//! `q_f` is the weighted mean of the factor's samples, so a 1.5× peak-end sample counts
//! more. Factors nobody sampled are left out and the remaining weights are renormalised,
//! so a missing sampler never drags a stay towards zero.

use sim_core::domain::guests::Archetype;
use sim_core::domain::stay::{FactTag, StayFactor, StayRecord, StayTuning};
use sim_core::math::clamp_finite;
use std::collections::BTreeMap;

/// Factor weights for an archetype, in [`StayFactor::ALL`] order. Equal weights if the
/// tuning table has no row for it.
pub fn weights_for(t: &StayTuning, archetype: Archetype) -> [f64; 8] {
    let i = Archetype::ALL
        .iter()
        .position(|a| *a == archetype)
        .unwrap_or(0);
    t.weights.get(i).copied().unwrap_or([0.125; 8])
}

/// Per-factor means of a stay (only factors with samples).
pub fn factor_means(rec: &StayRecord) -> BTreeMap<StayFactor, f64> {
    StayFactor::ALL
        .iter()
        .filter_map(|f| rec.factor_mean(*f).map(|m| (*f, m)))
        .collect()
}

/// `Σ w_f q_f` over the sampled factors, with the weights renormalised to sum to 1.
/// `None` if no factor was sampled.
pub fn weighted_factors(means: &BTreeMap<StayFactor, f64>, weights: &[f64; 8]) -> Option<f64> {
    let mut num = 0.0;
    let mut den = 0.0;
    for (i, f) in StayFactor::ALL.iter().enumerate() {
        if let Some(m) = means.get(f) {
            let w = weights[i].max(0.0);
            num += w * m;
            den += w;
        }
    }
    (den > 0.0).then(|| num / den)
}

/// Sum of delights and incidents. A well-handled incident gives `handled_refund` of it back.
pub fn notes_total(t: &StayTuning, rec: &StayRecord) -> f64 {
    rec.notes
        .iter()
        .map(|n| {
            if n.handled && n.delta < 0.0 {
                n.delta * (1.0 - t.handled_refund)
            } else {
                n.delta
            }
        })
        .filter(|d| d.is_finite())
        .sum()
}

/// Standard deviation of the score noise ε: `0.3 + 0.4 · pickiness`.
pub fn noise_sd(t: &StayTuning, pickiness: f64) -> f64 {
    t.noise_sd.0 + t.noise_sd.1 * pickiness.clamp(0.0, 1.0)
}

/// The final 0–10 score from its parts. A stay with no samples at all scores the neutral
/// value `fallback` (the current rating) before notes and noise.
pub fn combine(factors: Option<f64>, notes: f64, eps: f64, fallback: f64) -> f64 {
    let s = factors.unwrap_or(fallback) + notes + eps;
    clamp_finite(s, 0.0, 10.0, clamp_finite(fallback, 0.0, 10.0, 0.0))
}

/// Review probability: 40%, +25 points for extreme scores (≤ 5 or ≥ 9.5), +10 points when
/// asked, shifted a little by the guest's review habit (0.5 is neutral).
pub fn review_chance(t: &StayTuning, score: f64, asked: bool, habit: f64) -> f64 {
    let mut p = t.review_chance + t.review_habit_slope * (habit.clamp(0.0, 1.0) - 0.5);
    if score <= t.review_extreme_at.0 || score >= t.review_extreme_at.1 {
        p += t.review_extreme_bonus;
    }
    if asked {
        p += t.review_asked_bonus;
    }
    p.clamp(0.0, 1.0)
}

/// Highlight and complaint tags a factor can produce.
fn factor_tags(f: StayFactor, rec: &StayRecord) -> (Option<FactTag>, Option<FactTag>) {
    let has = |t: FactTag| rec.facts.contains(&t) || rec.notes.iter().any(|n| n.tag == t);
    let first = |ts: &[FactTag]| ts.iter().copied().find(|t| has(*t));
    match f {
        StayFactor::Cleanliness => (Some(FactTag::Spotless), Some(FactTag::Dusty)),
        StayFactor::Comfort => (
            Some(FactTag::ComfyBed),
            first(&[FactTag::TooHot, FactTag::TooCold]),
        ),
        StayFactor::Breakfast => (Some(FactTag::GreatBreakfast), Some(FactTag::LateBreakfast)),
        StayFactor::Host => (Some(FactTag::FriendlyHost), Some(FactTag::SlowReplies)),
        StayFactor::Quiet => (
            Some(FactTag::QuietNights),
            first(&[FactTag::ThinWalls, FactTag::NoisyKids]).or(Some(FactTag::ThinWalls)),
        ),
        StayFactor::Amenities => (
            (!has(FactTag::WeakWifi)).then_some(FactTag::FastWifi),
            first(&[FactTag::WeakWifi, FactTag::SharedBathroom]),
        ),
        StayFactor::Location => (Some(FactTag::EasyTransit), None),
        StayFactor::Value => (Some(FactTag::GoodValue), Some(FactTag::Overpriced)),
    }
}

fn bump(list: &mut Vec<(FactTag, f64)>, tag: FactTag, strength: f64) {
    match list.iter_mut().find(|(t, _)| *t == tag) {
        Some(e) => e.1 = e.1.max(strength),
        None => list.push((tag, strength)),
    }
}

/// One to three review tags: the top highlight first, then the top complaint, then the next
/// strongest of either (GDD "Reviews"). Notes count by their score effect; a factor counts
/// by its weight times how far its mean is past the highlight or complaint line.
pub fn pick_tags(
    t: &StayTuning,
    rec: &StayRecord,
    means: &BTreeMap<StayFactor, f64>,
    weights: &[f64; 8],
) -> Vec<FactTag> {
    let mut good: Vec<(FactTag, f64)> = Vec::new();
    let mut bad: Vec<(FactTag, f64)> = Vec::new();
    for n in &rec.notes {
        if n.delta > 0.0 {
            bump(&mut good, n.tag, n.delta);
        } else if n.delta < 0.0 {
            let refund = if n.handled { t.handled_refund } else { 0.0 };
            bump(&mut bad, n.tag, -n.delta * (1.0 - refund));
            if n.handled {
                bump(&mut good, FactTag::HandledWell, -n.delta * refund);
            }
        }
    }
    for (i, f) in StayFactor::ALL.iter().enumerate() {
        let Some(m) = means.get(f) else { continue };
        let (hi, lo) = factor_tags(*f, rec);
        if *m >= t.highlight_at
            && let Some(tag) = hi
        {
            bump(&mut good, tag, weights[i] * (m - t.highlight_at + 1.0));
        }
        if *m <= t.complaint_at
            && let Some(tag) = lo
        {
            bump(&mut bad, tag, weights[i] * (t.complaint_at - m + 1.0));
        }
    }
    let by_strength =
        |a: &(FactTag, f64), b: &(FactTag, f64)| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0));
    good.sort_by(by_strength);
    bad.sort_by(by_strength);

    let max = t.max_tags.clamp(1, 3);
    let mut tags = Vec::with_capacity(max);
    let mut g = good.into_iter().peekable();
    let mut b = bad.into_iter().peekable();
    tags.extend(g.next().map(|x| x.0));
    if tags.len() < max {
        tags.extend(b.next().map(|x| x.0));
    }
    while tags.len() < max {
        let next = match (g.peek(), b.peek()) {
            (Some(x), Some(y)) if x.1 >= y.1 => g.next(),
            (Some(_), Some(_)) => b.next(),
            (Some(_), None) => g.next(),
            (None, Some(_)) => b.next(),
            (None, None) => None,
        };
        match next {
            Some((tag, _)) => tags.push(tag),
            None => break,
        }
    }
    if tags.is_empty() {
        // Nothing stood out: name the best factor's highlight.
        let best = StayFactor::ALL
            .iter()
            .filter_map(|f| means.get(f).map(|m| (*f, *m)))
            .filter_map(|(f, m)| factor_tags(f, rec).0.map(|tag| (tag, m)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        tags.push(best.map_or(FactTag::FriendlyHost, |x| x.0));
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::stay::StayNote;

    fn rec_with(all: f64) -> StayRecord {
        let mut r = StayRecord::default();
        for f in StayFactor::ALL {
            r.sample(f, all, 1.0);
        }
        r
    }

    #[test]
    fn weights_rows_sum_to_one() {
        let t = StayTuning::default();
        for a in Archetype::ALL {
            let s: f64 = weights_for(&t, a).iter().sum();
            assert!((s - 1.0).abs() < 1e-9, "{a:?} sums to {s}");
        }
    }

    #[test]
    fn peak_end_samples_weigh_more() {
        let mut r = StayRecord::default();
        r.sample(StayFactor::Host, 10.0, 1.5);
        r.sample(StayFactor::Host, 5.0, 1.0);
        assert!((r.factor_mean(StayFactor::Host).unwrap() - 8.0).abs() < 1e-9);
    }

    #[test]
    fn weighted_sum_renormalises_missing_factors() {
        let w = [0.18, 0.12, 0.15, 0.12, 0.08, 0.05, 0.18, 0.12];
        let means: BTreeMap<_, _> = StayFactor::ALL.iter().map(|f| (*f, 8.0)).collect();
        assert!((weighted_factors(&means, &w).unwrap() - 8.0).abs() < 1e-9);
        let mut two = BTreeMap::new();
        two.insert(StayFactor::Cleanliness, 10.0); // w 0.18
        two.insert(StayFactor::Value, 4.0); // w 0.12
        let s = weighted_factors(&two, &w).unwrap();
        assert!((s - (0.18 * 10.0 + 0.12 * 4.0) / 0.30).abs() < 1e-9);
        assert_eq!(weighted_factors(&BTreeMap::new(), &w), None);
    }

    #[test]
    fn handled_incident_gives_half_back() {
        let t = StayTuning::default();
        let mut r = StayRecord::default();
        r.notes.push(StayNote {
            tag: FactTag::Leak,
            delta: -2.0,
            handled: true,
        });
        r.notes.push(StayNote {
            tag: FactTag::Cat,
            delta: 0.5,
            handled: false,
        });
        assert!((notes_total(&t, &r) - (-1.0 + 0.5)).abs() < 1e-9);
    }

    #[test]
    fn combine_clamps_and_falls_back() {
        assert_eq!(combine(Some(9.8), 1.0, 0.5, 8.0), 10.0);
        assert_eq!(combine(Some(1.0), -3.0, 0.0, 8.0), 0.0);
        assert_eq!(combine(None, 0.5, 0.0, 8.0), 8.5);
        assert_eq!(combine(Some(f64::NAN), 0.0, 0.0, 8.0), 8.0);
    }

    #[test]
    fn noise_sd_by_pickiness() {
        let t = StayTuning::default();
        assert!((noise_sd(&t, 0.0) - 0.3).abs() < 1e-12);
        assert!((noise_sd(&t, 1.0) - 0.7).abs() < 1e-12);
    }

    #[test]
    fn review_chance_matches_gdd() {
        let t = StayTuning::default();
        assert!((review_chance(&t, 8.0, false, 0.5) - 0.40).abs() < 1e-12);
        assert!((review_chance(&t, 9.5, false, 0.5) - 0.65).abs() < 1e-12);
        assert!((review_chance(&t, 5.0, false, 0.5) - 0.65).abs() < 1e-12);
        assert!((review_chance(&t, 8.0, true, 0.5) - 0.50).abs() < 1e-12);
        assert!((review_chance(&t, 9.7, true, 0.5) - 0.75).abs() < 1e-12);
        assert!((review_chance(&t, 8.0, false, 1.0) - 0.50).abs() < 1e-12);
    }

    #[test]
    fn tags_put_highlight_first_then_complaint() {
        let t = StayTuning::default();
        let w = [0.125; 8];
        let mut r = rec_with(7.5);
        r.sample(StayFactor::Breakfast, 10.0, 1.5); // mean 9.0 → highlight
        r.sample(StayFactor::Value, 2.0, 2.0); // mean 4.2 → complaint
        r.notes.push(StayNote {
            tag: FactTag::Cat,
            delta: 0.5,
            handled: false,
        });
        r.notes.push(StayNote {
            tag: FactTag::ColdShower,
            delta: -1.5,
            handled: false,
        });
        let means = factor_means(&r);
        let tags = pick_tags(&t, &r, &means, &w);
        assert_eq!(tags.len(), 3);
        assert_eq!(tags[0], FactTag::Cat);
        assert_eq!(tags[1], FactTag::ColdShower);
        assert_eq!(tags[2], FactTag::Overpriced);
    }

    #[test]
    fn tags_never_empty_and_use_facts() {
        let t = StayTuning::default();
        let w = [0.125; 8];
        let r = rec_with(7.0);
        let tags = pick_tags(&t, &r, &factor_means(&r), &w);
        assert_eq!(tags, vec![FactTag::Spotless]);

        let mut hot = rec_with(7.0);
        hot.sample(StayFactor::Comfort, 2.0, 3.0);
        hot.fact(FactTag::TooHot);
        hot.fact(FactTag::TooHot);
        assert_eq!(hot.facts, vec![FactTag::TooHot]);
        let tags = pick_tags(&t, &hot, &factor_means(&hot), &w);
        assert_eq!(tags, vec![FactTag::TooHot]);
    }

    #[test]
    fn handled_incident_adds_handled_well() {
        let t = StayTuning::default();
        let mut r = rec_with(7.0);
        r.notes.push(StayNote {
            tag: FactTag::Leak,
            delta: -2.0,
            handled: true,
        });
        let tags = pick_tags(&t, &r, &factor_means(&r), &[0.125; 8]);
        assert_eq!(tags, vec![FactTag::HandledWell, FactTag::Leak]);
    }
}
