//! Stays, stay scores, reviews and reputation. Owner: `sim-stay`.
//! GDD: "Guests, satisfaction and reviews" (Stay score, Reviews, Social play) and
//! "Progression" (Reputation tiers).
//!
//! Other features feed a stay through [`StayState::note`]: the house adds a `ColdShower`
//! incident, ops adds the breakfast quality sample, and so on. `sim-stay` turns the notes
//! into the score at checkout.

use crate::domain::guests::Channel;
use crate::ids::{BookingId, GuestId, NarrationId, ReviewId};
use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The eight stay factors, each 0–10.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StayFactor {
    /// Room and bathroom state.
    Cleanliness,
    /// Bed, linen, furniture, temperature.
    Comfort,
    /// Menu tier, freshness, timing, diet.
    Breakfast,
    /// Check-in, chat, messages.
    Host,
    /// Noise at night.
    Quiet,
    /// Wi-Fi, desk, parking, bikes, bathroom.
    Amenities,
    /// Fixed by the house plus local tips.
    Location,
    /// Price against fair price.
    Value,
}

impl StayFactor {
    /// All factors.
    pub const ALL: [StayFactor; 8] = [
        StayFactor::Cleanliness,
        StayFactor::Comfort,
        StayFactor::Breakfast,
        StayFactor::Host,
        StayFactor::Quiet,
        StayFactor::Amenities,
        StayFactor::Location,
        StayFactor::Value,
    ];
}

/// Fact tags: what actually happened, used for review highlights/complaints and narration.
/// Append-only. The narrator has a template phrase for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FactTag {
    /// Spotless room.
    Spotless,
    /// Dusty or messy room.
    Dusty,
    /// Comfortable bed.
    ComfyBed,
    /// Room too hot.
    TooHot,
    /// Room too cold.
    TooCold,
    /// Great breakfast.
    GreatBreakfast,
    /// Early breakfast arranged.
    EarlyBreakfast,
    /// Breakfast late or missing.
    LateBreakfast,
    /// Diet need met.
    DietMet,
    /// Diet need missed.
    DietMissed,
    /// Friendly host.
    FriendlyHost,
    /// Felt like visiting a friend (personal messages).
    FeltLikeFriend,
    /// Slow replies.
    SlowReplies,
    /// Long check-in wait.
    CheckInWait,
    /// Quiet nights.
    QuietNights,
    /// Thin walls / noise.
    ThinWalls,
    /// Noisy kids in the morning.
    NoisyKids,
    /// Fast Wi-Fi.
    FastWifi,
    /// Weak Wi-Fi.
    WeakWifi,
    /// Cold showers (boiler).
    ColdShower,
    /// Leak or closed bathroom.
    Leak,
    /// Shared bathroom queue.
    SharedBathroom,
    /// Bikes available.
    Bikes,
    /// Easy to get to the centre.
    EasyTransit,
    /// Great local tip.
    GreatTip,
    /// Keukenhof tip.
    KeukenhofTip,
    /// Warned to book tickets in time.
    TicketTip,
    /// Missed an attraction (sold out).
    MissedAttraction,
    /// The cat!
    Cat,
    /// Cat allergy.
    CatAllergy,
    /// The children were lovely.
    LovelyKids,
    /// Good value.
    GoodValue,
    /// Overpriced.
    Overpriced,
    /// A special surprise (cake, gift).
    Surprise,
    /// A problem handled well.
    HandledWell,
    /// Terrace breakfast.
    Terrace,
}

/// One delight or incident during a stay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StayNote {
    /// Tag.
    pub tag: FactTag,
    /// Score effect: positive for delights (0.3–1), negative for incidents (−0.5 … −3).
    pub delta: f64,
    /// For incidents: handled well (gives half back).
    pub handled: bool,
}

/// Running record of a stay in progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct StayRecord {
    /// Factor samples (0–10). Check-in and the last breakfast weigh 1.5× (peak-end).
    pub samples: BTreeMap<StayFactor, Vec<(f64, f64)>>,
    /// Delights and incidents.
    pub notes: Vec<StayNote>,
    /// Minutes of host chat during the stay.
    pub chat_minutes: u32,
}

impl StayRecord {
    /// Add a factor sample with a weight (1.0 normal, 1.5 for peak-end moments).
    pub fn sample(&mut self, factor: StayFactor, value: f64, weight: f64) {
        self.samples
            .entry(factor)
            .or_default()
            .push((value.clamp(0.0, 10.0), weight));
    }
}

/// Host reply tone to a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewReplyTone {
    /// Calm: recovers 2% acceptance for 90 days after a bad review.
    Calm,
    /// Defensive: costs 3%.
    Defensive,
}

/// A written review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
    /// Id.
    pub id: ReviewId,
    /// Booking.
    pub booking: BookingId,
    /// Guest.
    pub guest: GuestId,
    /// Channel it appears on.
    pub channel: Channel,
    /// Day written (checkout).
    pub written: Day,
    /// Day it becomes public (1–5 days later).
    pub publish: Day,
    /// Score 0–10.
    pub score: f64,
    /// Sub-scores.
    pub factors: BTreeMap<StayFactor, f64>,
    /// One to three tags (highlight first, then complaint).
    pub tags: Vec<FactTag>,
    /// Narration request for the text.
    pub text: Option<NarrationId>,
    /// Host reply, if any.
    pub reply: Option<ReviewReplyTone>,
}

/// Reputation tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ReputationTier {
    /// 0–9 reviews.
    New,
    /// 10+, rating 8.0+.
    Trusted,
    /// 40+, 8.8+.
    Favourite,
    /// 100+, 9.2+.
    LocalInstitution,
}

/// Saved stay/reputation state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StayState {
    /// Stays in progress, by booking.
    pub open: BTreeMap<BookingId, StayRecord>,
    /// All reviews (published and pending).
    pub reviews: Vec<Review>,
    /// Displayed rating on the 10-point scale (Bayesian mean).
    pub rating: f64,
    /// Published review count.
    pub review_count: u32,
    /// Tier.
    pub tier: ReputationTier,
    /// Acceptance modifier from review replies, with expiry day.
    pub reply_effects: Vec<(f64, Day)>,
}

impl Default for StayState {
    fn default() -> Self {
        StayState {
            open: BTreeMap::new(),
            reviews: Vec::new(),
            rating: 8.0,
            review_count: 0,
            tier: ReputationTier::New,
            reply_effects: Vec::new(),
        }
    }
}

impl StayState {
    /// Add a delight or incident to an open stay. No-op if the stay is not open.
    pub fn note(&mut self, booking: BookingId, tag: FactTag, delta: f64) {
        if let Some(r) = self.open.get_mut(&booking) {
            r.notes.push(StayNote {
                tag,
                delta,
                handled: false,
            });
        }
    }
    /// Add a factor sample to an open stay. No-op if the stay is not open.
    pub fn sample(&mut self, booking: BookingId, factor: StayFactor, value: f64, weight: f64) {
        if let Some(r) = self.open.get_mut(&booking) {
            r.sample(factor, value, weight);
        }
    }
}

/// Player commands for reviews.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StayCommand {
    /// Reply to a review (15 minutes).
    ReplyToReview {
        /// Review.
        review: ReviewId,
        /// Tone.
        tone: ReviewReplyTone,
    },
    /// Politely ask for a review at checkout (+10 points chance).
    AskForReview(BookingId),
}

/// Events emitted by stays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StayEvent {
    /// A stay was scored at checkout.
    StayScored {
        /// Booking.
        booking: BookingId,
        /// Score.
        score: f64,
    },
    /// A review went public.
    ReviewPublished(ReviewId),
    /// Rating changed.
    RatingChanged {
        /// Old.
        from: f64,
        /// New.
        to: f64,
    },
    /// Reached a new reputation tier.
    TierReached(ReputationTier),
}

/// Stay and review tuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StayTuning {
    /// Base review chance (0.40).
    pub review_chance: f64,
    /// Extra chance for extreme scores (≤5 or ≥9.5): 0.25.
    pub review_extreme_bonus: f64,
    /// Extra chance when asked: 0.10.
    pub review_asked_bonus: f64,
    /// Bayesian prior mean per difficulty (Cosy 8.5, Normal 8.0, Realistic 7.5).
    pub prior_mean: [f64; 3],
    /// Prior weight in reviews (5).
    pub prior_weight: f64,
    /// Months after which reviews count half (24).
    pub half_weight_after_days: u32,
    /// Score noise base sd (0.3) and pickiness slope (0.4).
    pub noise_sd: (f64, f64),
    /// Location base for the house (7.5 Diemen-Noord).
    pub location_base: f64,
    /// Days between checkout and publish (1–5).
    pub publish_delay: (u32, u32),
    /// Factor weights per archetype, in `StayFactor::ALL` order; each row sums to 1.
    pub weights: Vec<[f64; 8]>,
}

impl Default for StayTuning {
    fn default() -> Self {
        // Rows follow `Archetype::ALL` order. Columns: clean, comfort, breakfast, host,
        // quiet, amenities, location, value.
        StayTuning {
            review_chance: 0.40,
            review_extreme_bonus: 0.25,
            review_asked_bonus: 0.10,
            prior_mean: [8.5, 8.0, 7.5],
            prior_weight: 5.0,
            half_weight_after_days: 730,
            noise_sd: (0.3, 0.4),
            location_base: 7.5,
            publish_delay: (1, 5),
            weights: vec![
                [0.18, 0.12, 0.15, 0.12, 0.08, 0.05, 0.18, 0.12], // sightseer
                [0.15, 0.12, 0.08, 0.08, 0.07, 0.05, 0.15, 0.30], // event-goer
                [0.15, 0.13, 0.12, 0.05, 0.20, 0.20, 0.05, 0.10], // business
                [0.15, 0.15, 0.12, 0.15, 0.08, 0.15, 0.08, 0.12], // visiting family
                [0.15, 0.13, 0.12, 0.18, 0.17, 0.15, 0.05, 0.05], // science park
                [0.18, 0.20, 0.15, 0.10, 0.15, 0.12, 0.05, 0.05], // romantic
                [0.12, 0.13, 0.25, 0.10, 0.10, 0.15, 0.05, 0.10], // cyclist
                [0.15, 0.10, 0.10, 0.10, 0.05, 0.05, 0.10, 0.35], // budget
                [0.15, 0.15, 0.05, 0.10, 0.15, 0.15, 0.05, 0.20], // long stay
            ],
        }
    }
}
