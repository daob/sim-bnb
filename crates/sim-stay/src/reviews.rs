//! Checkout scoring, review decisions, publishing, the Bayesian rating, reputation tiers and
//! review replies (GDD "Stay score", "Reviews"; "Progression" for tiers).

use crate::score;
use sim_core::domain::events::Difficulty;
use sim_core::domain::household::WorkKind;
use sim_core::domain::stay::{
    ReputationTier, Review, ReviewReplyTone, StayCommand, StayEvent, StayRecord, StayTuning,
};
use sim_core::ids::BookingId;
use sim_core::math::clamp_finite;
use sim_core::narration::{GuestFacts, NarrationCard, Priority, ScoreBand};
use sim_core::rng::{normal, range_inclusive, unit};
use sim_core::{CommandOutcome, Ctx, Day, SimEventKind, StreamId, World};

/// Bayesian prior mean for a difficulty (Cosy 8.5, Normal 8.0, Realistic 7.5).
pub fn prior_mean(t: &StayTuning, d: Difficulty) -> f64 {
    let i = match d {
        Difficulty::Cosy => 0,
        Difficulty::Normal => 1,
        Difficulty::Realistic => 2,
    };
    t.prior_mean[i]
}

/// Weight of a published review on `today`: 1, or `old_review_weight` once it is older than
/// `half_weight_after_days` (24 months).
pub fn review_weight(t: &StayTuning, published: Day, today: Day) -> f64 {
    if published.days_until(today) > t.half_weight_after_days as i64 {
        t.old_review_weight
    } else {
        1.0
    }
}

/// Bayesian mean `(m · k + Σ w_i s_i) / (k + Σ w_i)` with prior mean `m` worth `k` reviews.
pub fn bayes_rating(
    prior: f64,
    prior_weight: f64,
    reviews: impl IntoIterator<Item = (f64, f64)>,
) -> f64 {
    let mut num = prior * prior_weight;
    let mut den = prior_weight;
    for (s, w) in reviews {
        num += s * w;
        den += w;
    }
    let r = if den > 0.0 { num / den } else { prior };
    clamp_finite(r, 0.0, 10.0, prior)
}

/// Highest reputation tier reached with `count` published reviews and `rating`.
pub fn tier_for(t: &StayTuning, count: u32, rating: f64) -> ReputationTier {
    let ladder = [
        ReputationTier::Trusted,
        ReputationTier::Favourite,
        ReputationTier::LocalInstitution,
    ];
    let mut tier = ReputationTier::New;
    for (i, (n, r)) in t.tiers.iter().enumerate() {
        if count >= *n && rating >= *r {
            tier = ladder[i];
        }
    }
    tier
}

/// Score a finished stay, decide on a review and queue its narration. Draws exactly four
/// numbers from the stay stream (ε takes two), whatever the outcome.
pub fn checkout(world: &mut World, ctx: &mut Ctx, booking: BookingId, rec: StayRecord) {
    let tuning = ctx.tuning;
    let t = &tuning.stay;
    let Some(b) = world.demand.bookings.get(&booking).cloned() else {
        return;
    };
    let guest = world.demand.guests.get(&b.guest).cloned();
    let archetype = guest
        .as_ref()
        .map_or(sim_core::domain::guests::Archetype::CitySightseer, |g| {
            g.archetype
        });
    let pickiness = guest.as_ref().map_or(0.5, |g| g.traits.pickiness);
    let habit = guest.as_ref().map_or(0.5, |g| g.traits.review_habit);

    let weights = score::weights_for(t, archetype);
    let means = score::factor_means(&rec);
    let factors = score::weighted_factors(&means, &weights);
    let notes = score::notes_total(t, &rec);
    let today = world.today();

    let rng = world.rng.stream(StreamId::Stay);
    let eps = normal(rng, 0.0, score::noise_sd(t, pickiness));
    let roll = unit(rng);
    let (lo, hi) = t.publish_delay;
    let delay = range_inclusive(rng, lo as i64, hi as i64).max(0) as u32;

    let s = score::combine(factors, notes, eps, world.stay.rating);
    ctx.emit(SimEventKind::Stay(StayEvent::StayScored {
        booking,
        score: s,
    }));

    let asked = rec.review_asked || b.review_asked;
    if roll >= score::review_chance(t, s, asked, habit) {
        return;
    }
    let tags = score::pick_tags(t, &rec, &means, &weights);
    let publish = today.plus(delay);
    let id = world.ids.review();
    let text = guest.map(|g| {
        let room = world
            .house
            .room(b.room)
            .map_or_else(|| "room".to_string(), |r| r.key.clone());
        let card = NarrationCard::Review {
            guest: GuestFacts {
                guest: g.id,
                first_name: g.first_name.clone(),
                archetype: g.archetype,
                lang: g.lang,
                party: b.party,
                wishlist: g.wishlist.clone(),
            },
            booking,
            nights: b.nights,
            room,
            band: ScoreBand::of(s),
            tags: tags.clone(),
        };
        world.request_narration(card, Priority::Soon, publish.start())
    });
    world.stay.reviews.push(Review {
        id,
        booking,
        guest: b.guest,
        channel: b.channel,
        written: today,
        publish,
        score: s,
        factors: means,
        tags,
        text,
        reply: None,
    });
}

/// Day-start hook: publish reviews due today, drop expired reply effects, and recompute the
/// rating (reviews age into half weight) and the tier.
pub fn day_start(world: &mut World, ctx: &mut Ctx) {
    let today = world.today();
    for r in world.stay.reviews.iter().filter(|r| r.publish == today) {
        ctx.emit(SimEventKind::Stay(StayEvent::ReviewPublished(r.id)));
    }
    world.stay.reply_effects.retain(|(_, until)| today < *until);
    refresh_rating(world, ctx);
}

/// Recompute `rating`, `review_count` and `tier` from the published reviews, emitting
/// `RatingChanged` and `TierReached` as they change.
pub fn refresh_rating(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.stay;
    let today = world.today();
    let prior = prior_mean(t, world.events.difficulty);
    let st = &mut world.stay;
    let mut count = 0u32;
    let rating = bayes_rating(
        prior,
        t.prior_weight,
        st.published_on(today).map(|r| {
            count += 1;
            (r.score, review_weight(t, r.publish, today))
        }),
    );
    let old = st.rating;
    st.rating = rating;
    st.review_count = count;
    if (rating - old).abs() > 1e-12 {
        ctx.emit(SimEventKind::Stay(StayEvent::RatingChanged {
            from: old,
            to: rating,
        }));
    }
    let tier = tier_for(t, count, rating);
    if tier > st.tier {
        ctx.emit(SimEventKind::Stay(StayEvent::TierReached(tier)));
    }
    st.tier = tier;
}

/// Handle a stay command.
pub fn handle(world: &mut World, cmd: &StayCommand, ctx: &mut Ctx) -> CommandOutcome {
    let tuning = ctx.tuning;
    let t = &tuning.stay;
    let today = world.today();
    match cmd {
        StayCommand::AskForReview(b) => match world.stay.open.get_mut(b) {
            Some(rec) => {
                rec.review_asked = true;
                CommandOutcome::Applied
            }
            None => CommandOutcome::Rejected("stay_not_open".into()),
        },
        StayCommand::ReplyToReview { review, tone } => {
            let Some(r) = world.stay.reviews.iter_mut().find(|r| r.id == *review) else {
                return CommandOutcome::Rejected("review_not_found".into());
            };
            if r.publish > today {
                return CommandOutcome::Rejected("review_not_published".into());
            }
            if r.reply.is_some() {
                return CommandOutcome::Rejected("already_replied".into());
            }
            r.reply = Some(*tone);
            let effect = match tone {
                ReviewReplyTone::Calm if r.score < t.bad_review_below => Some(t.calm_reply_effect),
                ReviewReplyTone::Calm => None,
                ReviewReplyTone::Defensive => Some(t.defensive_reply_effect),
            };
            if let Some(e) = effect {
                world
                    .stay
                    .reply_effects
                    .push((e, today.plus(t.reply_effect_days)));
            }
            if let Some(host) = world.household.host.as_mut() {
                host.log_work(t.reply_minutes, WorkKind::Admin, &tuning.household);
            }
            CommandOutcome::Applied
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_by_difficulty() {
        let t = StayTuning::default();
        assert_eq!(prior_mean(&t, Difficulty::Cosy), 8.5);
        assert_eq!(prior_mean(&t, Difficulty::Normal), 8.0);
        assert_eq!(prior_mean(&t, Difficulty::Realistic), 7.5);
    }

    #[test]
    fn bayes_rating_maths() {
        // No reviews: the prior.
        assert_eq!(bayes_rating(8.0, 5.0, []), 8.0);
        // One 10: (40 + 10) / 6.
        assert!((bayes_rating(8.0, 5.0, [(10.0, 1.0)]) - 50.0 / 6.0).abs() < 1e-12);
        // Five 6s balance the prior: (40 + 30) / 10 = 7.
        assert!((bayes_rating(8.0, 5.0, [(6.0, 1.0); 5]) - 7.0).abs() < 1e-12);
        // A half-weight 4 and a full 10: (40 + 2 + 10) / 6.5.
        let r = bayes_rating(8.0, 5.0, [(4.0, 0.5), (10.0, 1.0)]);
        assert!((r - 52.0 / 6.5).abs() < 1e-12);
        // Many reviews converge on their mean.
        let r = bayes_rating(8.0, 5.0, std::iter::repeat_n((9.0, 1.0), 995));
        assert!((r - 8.995).abs() < 1e-9);
    }

    #[test]
    fn reviews_older_than_24_months_count_half() {
        let t = StayTuning::default();
        assert_eq!(review_weight(&t, Day(0), Day(730)), 1.0);
        assert_eq!(review_weight(&t, Day(0), Day(731)), 0.5);
    }

    #[test]
    fn tiers_follow_gdd() {
        let t = StayTuning::default();
        assert_eq!(tier_for(&t, 9, 9.9), ReputationTier::New);
        assert_eq!(tier_for(&t, 10, 7.99), ReputationTier::New);
        assert_eq!(tier_for(&t, 10, 8.0), ReputationTier::Trusted);
        assert_eq!(tier_for(&t, 39, 9.5), ReputationTier::Trusted);
        assert_eq!(tier_for(&t, 40, 8.8), ReputationTier::Favourite);
        assert_eq!(tier_for(&t, 100, 9.1), ReputationTier::Favourite);
        assert_eq!(tier_for(&t, 100, 9.2), ReputationTier::LocalInstitution);
    }
}
