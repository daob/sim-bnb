//! STY-1 subsystem tests: stay lifecycle, nightly samples, reviews, rating, replies and the
//! pricing acceptance check.

mod common;

use common::Game;
use sim_core::domain::events::Difficulty;
use sim_core::domain::guests::{Archetype, BookingStatus, GuestTraits};
use sim_core::domain::stay::{
    FactTag, ReputationTier, Review, ReviewReplyTone, StayCommand, StayEvent, StayFactor,
};
use sim_core::ids::{BookingId, GuestId, ReviewId};
use sim_core::narration::{NarrationCard, ScoreBand};
use sim_core::rng::{unit, weighted_index};
use sim_core::{Cents, CommandOutcome, Day, SimEventKind, StreamId};

fn traits() -> GuestTraits {
    GuestTraits {
        chattiness: 0.5,
        tidiness: 0.5,
        noise: 0.2,
        pickiness: 0.5,
        review_habit: 0.5,
    }
}

/// Check in at 15:00 on `arrival`, sleep each night, check out at 11:00 on departure.
fn run_stay(g: &mut Game, b: BookingId) {
    let (arrival, nights) = {
        let bk = &g.world.demand.bookings[&b];
        (bk.arrival.0, bk.nights)
    };
    g.at(arrival, 15);
    g.set_status(b, BookingStatus::CheckedIn);
    g.tick();
    for d in arrival..arrival + nights {
        g.at(d, 20);
        g.mild_weather();
        g.day_end(d);
    }
    g.at(arrival + nights, 11);
    g.set_status(b, BookingStatus::CheckedOut);
    g.tick();
}

#[test]
fn check_in_opens_and_check_out_scores_once() {
    let mut g = Game::new(1);
    let guest = g.guest(Archetype::CitySightseer, traits());
    let b = g.book(guest, 2, vec![Cents::euros(105); 2]);
    g.at(1, 12);
    g.tick();
    assert!(g.world.stay.open.is_empty(), "confirmed is not open");
    g.at(2, 15);
    g.set_status(b, BookingStatus::CheckedIn);
    g.tick();
    assert!(g.world.stay.open.contains_key(&b));
    g.tick();
    assert_eq!(g.world.stay.open.len(), 1);
    g.at(4, 11);
    g.set_status(b, BookingStatus::CheckedOut);
    g.tick();
    assert!(g.world.stay.open.is_empty());
    g.tick();
    let scores = g.scores();
    assert_eq!(scores.len(), 1);
    assert_eq!(scores[0].0, b);
    assert!((0.0..=10.0).contains(&scores[0].1));
}

#[test]
fn cancelled_stay_is_dropped_unscored() {
    let mut g = Game::new(1);
    let guest = g.guest(Archetype::Business, traits());
    let b = g.book(guest, 2, vec![Cents::euros(105); 3]);
    g.at(2, 15);
    g.set_status(b, BookingStatus::CheckedIn);
    g.tick();
    g.set_status(b, BookingStatus::HostCancelled);
    g.tick();
    assert!(g.world.stay.open.is_empty());
    assert!(g.scores().is_empty());
}

#[test]
fn scan_cursor_skips_finished_bookings_but_sees_new_ones() {
    let mut g = Game::new(1);
    let guest = g.guest(Archetype::CitySightseer, traits());
    let a = g.book(guest, 1, vec![Cents::euros(105)]);
    run_stay(&mut g, a);
    assert!(g.world.stay.scan_from > a.0);
    let b = g.book(guest, 5, vec![Cents::euros(105)]);
    run_stay(&mut g, b);
    assert_eq!(g.scores().len(), 2);
    // After a load the cursor is not saved; a fresh scan still works.
    g.world.stay.scan_from = 0;
    g.tick();
    assert_eq!(g.scores().len(), 2);
}

#[test]
fn nightly_samples_each_factor_once_per_night() {
    let mut g = Game::new(1);
    let guest = g.guest(Archetype::CitySightseer, traits());
    let b = g.book(guest, 2, vec![Cents::euros(105); 3]);
    g.at(2, 15);
    g.set_status(b, BookingStatus::CheckedIn);
    g.tick();
    for d in 2..5 {
        g.mild_weather();
        g.day_end(d);
    }
    let rec = &g.world.stay.open[&b];
    for f in [
        StayFactor::Comfort,
        StayFactor::Quiet,
        StayFactor::Amenities,
        StayFactor::Location,
        StayFactor::Value,
        StayFactor::Cleanliness,
    ] {
        assert_eq!(rec.samples[&f].len(), 3, "{f:?}");
    }
    assert!(!rec.samples.contains_key(&StayFactor::Breakfast));
    // Good bed and decor: 8.0 + 0.3.
    assert!((rec.factor_mean(StayFactor::Comfort).unwrap() - 8.3).abs() < 1e-9);
    // Attic without mesh: shared bathroom; weak Wi-Fi is a fact only (the house notes it).
    assert!((rec.factor_mean(StayFactor::Amenities).unwrap() - 7.0).abs() < 1e-9);
    assert!(rec.facts.contains(&FactTag::SharedBathroom));
    assert!(rec.facts.contains(&FactTag::WeakWifi));
    // Quiet: 9 − insulation (80 → 0.4) − one child 0.3.
    assert!((rec.factor_mean(StayFactor::Quiet).unwrap() - 8.3).abs() < 1e-9);
    // q = 1.0 room, standard segment: fair €105, so Value = 8.
    assert!((rec.factor_mean(StayFactor::Value).unwrap() - 8.0).abs() < 1e-9);
    assert_eq!(rec.factor_mean(StayFactor::Location), Some(7.5));
}

#[test]
fn heatwave_night_without_ac_lowers_comfort_and_tags_too_hot() {
    let mut g = Game::new(1);
    let guest = g.guest(Archetype::Romantic, traits());
    let b = g.book(guest, 2, vec![Cents::euros(140); 2]);
    g.at(2, 15);
    g.set_status(b, BookingStatus::CheckedIn);
    g.tick();
    g.weather(32.0, true);
    g.day_end(2);
    g.at(3, 20);
    g.weather(33.0, true);
    g.day_end(3);
    let rec = &g.world.stay.open[&b];
    assert!((rec.factor_mean(StayFactor::Comfort).unwrap() - 6.3).abs() < 1e-9);
    assert!(rec.facts.contains(&FactTag::TooHot));
}

#[test]
fn other_noisy_guests_lower_quiet() {
    let mut g = Game::new(1);
    let small = g
        .world
        .house
        .rooms
        .iter()
        .find(|r| r.key == "small_bedroom")
        .map(|r| r.id)
        .unwrap();
    let room = g.world.house.room_mut(small).unwrap();
    room.role = sim_core::domain::house::RoomRole::Guest;
    room.bed_tier = Some(sim_core::domain::house::Tier::Basic);
    let quiet_guest = g.guest(Archetype::Business, traits());
    let party = g.guest(
        Archetype::EventGoer,
        GuestTraits {
            noise: 0.8,
            ..traits()
        },
    );
    let a = g.book(quiet_guest, 2, vec![Cents::euros(105)]);
    let b = g.book(party, 2, vec![Cents::euros(80)]);
    g.world.demand.bookings.get_mut(&b).unwrap().room = small;
    g.at(2, 15);
    g.set_status(a, BookingStatus::CheckedIn);
    g.set_status(b, BookingStatus::CheckedIn);
    g.tick();
    g.mild_weather();
    g.day_end(2);
    let rec = &g.world.stay.open[&a];
    // 8.3 − 2.5 × 0.8.
    assert!((rec.factor_mean(StayFactor::Quiet).unwrap() - 6.3).abs() < 1e-9);
    assert!(rec.facts.contains(&FactTag::ThinWalls));
}

/// Find a seed where the first stay writes a review.
fn reviewed_game(asked: bool) -> (Game, BookingId) {
    for seed in 1..200 {
        let mut g = Game::new(seed);
        let guest = g.guest(Archetype::CitySightseer, traits());
        let b = g.book(guest, 2, vec![Cents::euros(105); 2]);
        g.at(2, 15);
        g.set_status(b, BookingStatus::CheckedIn);
        g.tick();
        if asked {
            assert_eq!(g.cmd(StayCommand::AskForReview(b)), CommandOutcome::Applied);
        }
        for d in 2..4 {
            g.mild_weather();
            g.day_end(d);
        }
        g.at(4, 11);
        g.set_status(b, BookingStatus::CheckedOut);
        g.tick();
        if !g.world.stay.reviews.is_empty() {
            return (g, b);
        }
    }
    panic!("no review in 200 seeds");
}

#[test]
fn review_is_written_published_later_and_moves_the_rating() {
    let (mut g, b) = reviewed_game(false);
    let r: Review = g.world.stay.reviews[0].clone();
    assert_eq!(r.booking, b);
    assert_eq!(r.written, Day(4));
    assert!((Day(5)..=Day(9)).contains(&r.publish));
    assert!((1..=3).contains(&r.tags.len()));
    assert_eq!(r.factors.len(), 6);
    let score = g.scores()[0].1;
    assert_eq!(r.score, score);

    // Narration card queued, due on the publish day.
    let req = g.world.narration.pending.last().expect("narration request");
    assert_eq!(Some(req.id), r.text);
    assert_eq!(req.due, r.publish.start());
    match &req.card {
        NarrationCard::Review {
            booking,
            nights,
            room,
            band,
            tags,
            guest,
        } => {
            assert_eq!(*booking, b);
            assert_eq!(*nights, 2);
            assert_eq!(room, "attic");
            assert_eq!(*band, ScoreBand::of(score));
            assert_eq!(tags, &r.tags);
            assert_eq!(guest.first_name, "Ilse");
        }
        other => panic!("wrong card {other:?}"),
    }

    // Not public before the publish day.
    g.day_start(r.publish.0 - 1);
    assert_eq!(g.world.stay.review_count, 0);
    assert_eq!(g.world.stay.rating, 8.0);
    g.events.clear();
    g.day_start(r.publish.0);
    assert_eq!(g.world.stay.review_count, 1);
    let expected = (8.0 * 5.0 + score) / 6.0;
    assert!((g.world.stay.rating - expected).abs() < 1e-12);
    let kinds: Vec<_> = g.events.iter().map(|e| e.kind.clone()).collect();
    assert!(kinds.contains(&SimEventKind::Stay(StayEvent::ReviewPublished(r.id))));
    assert!(
        kinds
            .iter()
            .any(|k| matches!(k, SimEventKind::Stay(StayEvent::RatingChanged { .. })))
    );
}

#[test]
fn rating_prior_follows_difficulty_and_old_reviews_count_half() {
    let mut g = Game::new(1);
    g.world.events.difficulty = Difficulty::Realistic;
    g.day_start(0);
    assert_eq!(g.world.stay.rating, 7.5);
    g.world.events.difficulty = Difficulty::Normal;
    let review = |id: u32, score: f64, publish: u32| Review {
        id: ReviewId(id),
        booking: BookingId(id),
        guest: GuestId(0),
        channel: sim_core::domain::guests::Channel::PlatformA,
        written: Day(publish),
        publish: Day(publish),
        score,
        factors: Default::default(),
        tags: vec![FactTag::Spotless],
        text: None,
        reply: None,
    };
    g.world.stay.reviews = vec![review(1, 4.0, 0), review(2, 10.0, 700)];
    g.day_start(730);
    assert!((g.world.stay.rating - (40.0 + 4.0 + 10.0) / 7.0).abs() < 1e-12);
    g.day_start(731);
    assert!((g.world.stay.rating - (40.0 + 2.0 + 10.0) / 6.5).abs() < 1e-12);
    assert_eq!(g.world.stay.review_count, 2);
}

#[test]
fn tier_rises_with_reviews() {
    let mut g = Game::new(1);
    g.world.stay.reviews = (0..40)
        .map(|i| Review {
            id: ReviewId(i),
            booking: BookingId(i),
            guest: GuestId(0),
            channel: sim_core::domain::guests::Channel::PlatformA,
            written: Day(0),
            publish: Day(1),
            score: 9.5,
            factors: Default::default(),
            tags: vec![FactTag::Spotless],
            text: None,
            reply: None,
        })
        .collect();
    g.day_start(1);
    // (40 + 380) / 45 = 9.33 with 40 reviews: Favourite.
    assert_eq!(g.world.stay.tier, ReputationTier::Favourite);
    assert!(
        g.events.iter().any(
            |e| e.kind == SimEventKind::Stay(StayEvent::TierReached(ReputationTier::Favourite))
        )
    );
}

#[test]
fn asking_for_a_review_raises_the_chance() {
    let t = sim_core::domain::stay::StayTuning::default();
    assert!(sim_stay::score::review_chance(&t, 8.0, true, 0.5) > 0.49);
    let (g, b) = reviewed_game(true);
    assert!(g.world.stay.reviews.iter().any(|r| r.booking == b));
    let mut g = Game::new(1);
    assert_eq!(
        g.cmd(StayCommand::AskForReview(BookingId(99))),
        CommandOutcome::Rejected("stay_not_open".into())
    );
}

#[test]
fn review_replies_cost_time_and_change_acceptance() {
    let (mut g, _) = reviewed_game(false);
    let id = g.world.stay.reviews[0].id;
    let publish = g.world.stay.reviews[0].publish;
    let reply = |tone| StayCommand::ReplyToReview { review: id, tone };
    assert_eq!(
        g.cmd(reply(ReviewReplyTone::Calm)),
        CommandOutcome::Rejected("review_not_published".into())
    );
    g.day_start(publish.0);
    g.world.stay.reviews[0].score = 5.0; // a bad review
    let hours = g.world.household.host.as_ref().unwrap().hours_week;
    assert_eq!(g.cmd(reply(ReviewReplyTone::Calm)), CommandOutcome::Applied);
    let host = g.world.household.host.as_ref().unwrap();
    assert!((host.hours_week - hours - 0.25).abs() < 1e-12);
    assert_eq!(
        g.cmd(reply(ReviewReplyTone::Defensive)),
        CommandOutcome::Rejected("already_replied".into())
    );
    assert!((g.world.stay.reply_acceptance_mult(publish) - 1.02).abs() < 1e-12);
    assert_eq!(g.world.stay.reply_acceptance_mult(publish.plus(90)), 1.0);
    g.day_start(publish.0 + 90);
    assert!(g.world.stay.reply_effects.is_empty());

    // A defensive reply costs 3%.
    g.world.stay.reviews[0].reply = None;
    assert_eq!(
        g.cmd(reply(ReviewReplyTone::Defensive)),
        CommandOutcome::Applied
    );
    assert!((g.world.stay.reply_acceptance_mult(g.world.today()) - 0.97).abs() < 1e-12);
    assert_eq!(
        g.cmd(StayCommand::ReplyToReview {
            review: ReviewId(9999),
            tone: ReviewReplyTone::Calm
        }),
        CommandOutcome::Rejected("review_not_found".into())
    );
}

#[test]
fn notes_from_other_features_change_the_score() {
    let mut base = Vec::new();
    let mut hit = Vec::new();
    for seed in 1..40 {
        for (incident, out) in [(false, &mut base), (true, &mut hit)] {
            let mut g = Game::new(seed);
            let guest = g.guest(Archetype::CitySightseer, traits());
            let b = g.book(guest, 2, vec![Cents::euros(105); 2]);
            g.at(2, 15);
            g.set_status(b, BookingStatus::CheckedIn);
            g.tick();
            if incident {
                g.world.stay.note(b, FactTag::ColdShower, -1.5);
            }
            for d in 2..4 {
                g.mild_weather();
                g.day_end(d);
            }
            g.at(4, 11);
            g.set_status(b, BookingStatus::CheckedOut);
            g.tick();
            out.push(g.scores()[0].1);
        }
    }
    for (a, b) in base.iter().zip(&hit) {
        assert!((a - b - 1.5).abs() < 1e-9 || *b == 0.0 || *a == 10.0);
    }
}

/// Acceptance: pricing 20% above fair costs 0.15–0.4 points on average, over the Diemen
/// archetype mix, with real nightly samples (same seeds, so the noise cancels).
#[test]
fn pricing_20_percent_above_fair_costs_015_to_04_points() {
    let shares: Vec<f64> = sim_core::Tuning::default()
        .demand
        .archetypes
        .iter()
        .map(|a| a.share)
        .collect();
    let mut diffs = Vec::new();
    for seed in 0..600u64 {
        let mut pair = Vec::new();
        for markup in [1.0, 1.2] {
            let mut g = Game::new(seed);
            let (archetype, tr) = {
                let rng = g.world.rng.stream(StreamId::Misc);
                let i = weighted_index(rng, &shares).unwrap_or(0);
                let tr = GuestTraits {
                    chattiness: unit(rng),
                    tidiness: unit(rng),
                    noise: unit(rng),
                    pickiness: unit(rng),
                    review_habit: unit(rng),
                };
                (Archetype::ALL[i], tr)
            };
            let guest = g.guest(archetype, tr);
            let fair = g.fair(guest);
            let price = Cents((fair.0 as f64 * markup).round() as i64);
            let b = g.book(guest, 2, vec![price; 2]);
            g.at(2, 15);
            g.set_status(b, BookingStatus::CheckedIn);
            g.tick();
            // Stand-ins for the ops samples, so all eight factors are present.
            for f in [StayFactor::Breakfast, StayFactor::Host] {
                g.world.stay.sample(b, f, 8.0, 1.0);
            }
            run_stay_rest(&mut g, b);
            pair.push(g.scores()[0].1);
        }
        diffs.push(pair[0] - pair[1]);
    }
    let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
    println!(
        "pricing +20%: mean score cost {mean:.3} over {} stays",
        diffs.len()
    );
    assert!((0.15..=0.4).contains(&mean), "mean cost {mean}");
}

fn run_stay_rest(g: &mut Game, b: BookingId) {
    let (arrival, nights) = {
        let bk = &g.world.demand.bookings[&b];
        (bk.arrival.0, bk.nights)
    };
    for d in arrival..arrival + nights {
        g.at(d, 20);
        g.mild_weather();
        g.day_end(d);
    }
    g.at(arrival + nights, 11);
    g.set_status(b, BookingStatus::CheckedOut);
    g.tick();
}
