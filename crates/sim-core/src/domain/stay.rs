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
    /// The host asked politely for a review (`StayCommand::AskForReview`): +10 points chance.
    #[serde(default)]
    pub review_asked: bool,
    /// Facts observed during the stay that have no score effect of their own (they show in
    /// the factor samples instead), e.g. `TooHot` on a hot night without AC. Used to pick
    /// review tags. No duplicates.
    #[serde(default)]
    pub facts: Vec<FactTag>,
}

impl StayRecord {
    /// Add a factor sample with a weight (1.0 normal, 1.5 for peak-end moments).
    pub fn sample(&mut self, factor: StayFactor, value: f64, weight: f64) {
        self.samples.entry(factor).or_default().push((
            crate::math::clamp_finite(value, 0.0, 10.0, 5.0),
            crate::math::clamp_finite(weight, 0.0, 10.0, 1.0),
        ));
    }
    /// Record a fact (no score effect); duplicates are ignored.
    pub fn fact(&mut self, tag: FactTag) {
        if !self.facts.contains(&tag) {
            self.facts.push(tag);
        }
    }
    /// Weighted mean of a factor's samples, if it has any.
    pub fn factor_mean(&self, factor: StayFactor) -> Option<f64> {
        let samples = self.samples.get(&factor)?;
        let w: f64 = samples.iter().map(|(_, w)| w.max(0.0)).sum();
        if w <= 0.0 {
            return None;
        }
        let m = samples.iter().map(|(v, w)| v * w.max(0.0)).sum::<f64>() / w;
        m.is_finite().then_some(m.clamp(0.0, 10.0))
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
    /// Lowest booking id that may still open or close a stay. A scan cursor only: it is
    /// rebuilt from the bookings after a load, so it is not saved or hashed.
    #[serde(skip)]
    pub scan_from: u32,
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
            scan_from: 0,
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
    /// Acceptance multiplier from review replies still active on `day` (GDD "Reviews": a calm
    /// reply to a bad review +2% for 90 days, a defensive reply −3%). Demand multiplies its
    /// booking acceptance by this. Never below 0.
    pub fn reply_acceptance_mult(&self, day: Day) -> f64 {
        let sum: f64 = self
            .reply_effects
            .iter()
            .filter(|(_, until)| day < *until)
            .map(|(m, _)| m)
            .sum();
        (1.0 + sum).max(0.0)
    }
    /// Reviews that are public on `day`.
    pub fn published_on(&self, day: Day) -> impl Iterator<Item = &Review> {
        self.reviews.iter().filter(move |r| r.publish <= day)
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
    /// Peak-end weight for check-in and last-breakfast samples (1.5). Samplers pass it to
    /// [`StayState::sample`]; ordinary samples weigh 1.0.
    pub peak_end_weight: f64,
    /// Share of an incident given back when it was handled well (0.5).
    pub handled_refund: f64,
    /// Comfort by bed tier (basic, good, premium). Not in the GDD.
    pub comfort_bed: [f64; 3],
    /// Comfort with no bed at all. Not in the GDD.
    pub comfort_no_bed: f64,
    /// Comfort added by decor tier (basic, good, premium). Not in the GDD.
    pub comfort_decor: [f64; 3],
    /// Bed condition below which comfort drops (50). Not in the GDD.
    pub bed_worn_below: f64,
    /// Comfort lost at bed condition 0, scaled linearly from `bed_worn_below` (2). Not in the GDD.
    pub bed_worn_max_penalty: f64,
    /// A day at or above this maximum temperature is hot (27 °C, the heatwave line).
    pub hot_temp_c: f64,
    /// Comfort lost on a heatwave night without AC (GDD: −2).
    pub heatwave_no_ac_penalty: f64,
    /// Comfort lost on a hot (non-heatwave) night without AC (1). Not in the GDD.
    pub hot_no_ac_penalty: f64,
    /// A day at or below this maximum temperature needs heating (5 °C). Not in the GDD.
    pub cold_temp_c: f64,
    /// Comfort lost on a cold night with the heating broken (3). Not in the GDD.
    pub cold_no_heating_penalty: f64,
    /// Quiet before any noise (9). Not in the GDD.
    pub quiet_base: f64,
    /// Quiet lost at insulation condition 0, linear in `1 − c/100` (2). Not in the GDD.
    pub quiet_insulation_slope: f64,
    /// Quiet lost per other guest party, times their noise trait 0–1 (2.5). Not in the GDD.
    pub quiet_other_guest_noise: f64,
    /// Quiet lost per child in the household (0.3). Not in the GDD.
    pub quiet_child_noise: f64,
    /// Extra quiet lost per early-rising child, "noise before 7" (1). Not in the GDD.
    pub quiet_early_riser_noise: f64,
    /// Quiet lost per point of event multiplier above 1 (street noise on event nights, 0.5).
    pub quiet_event_noise: f64,
    /// Quiet added by soundproofing (GDD: +2).
    pub quiet_soundproof_bonus: f64,
    /// A noise source costing at least this much Quiet becomes a `ThinWalls` / `NoisyKids`
    /// fact (1). Not in the GDD.
    pub quiet_noise_fact_at: f64,
    /// Amenities before extras (6). Not in the GDD.
    pub amen_base: f64,
    /// Amenities for an en-suite bathroom (1.5). Not in the GDD.
    pub amen_en_suite: f64,
    /// Amenities for a desk (0.5). Not in the GDD.
    pub amen_desk: f64,
    /// Amenities when guest bikes are available (0.5). Not in the GDD.
    pub amen_bikes: f64,
    /// Amenities for good Wi-Fi (+1), weak Wi-Fi (0), Wi-Fi down (−1). Not in the GDD. Weak
    /// and broken Wi-Fi also get a `WeakWifi` note from the house, so these stay small.
    pub amen_wifi: (f64, f64, f64),
    /// Amenities lost while the plumbing is broken (1). Not in the GDD.
    pub amen_plumbing_broken: f64,
    /// Floors at or above this have weak Wi-Fi without mesh (2 = attic; mirrors the house).
    pub weak_wifi_floor: u8,
    /// Location added per local-tip note (0.5). Not in the GDD.
    pub location_tip_bonus: f64,
    /// Cap on the location tip bonus (1.5). Not in the GDD.
    pub location_tip_max: f64,
    /// Value factor: `clamp(base + slope · (P_fair − P)/P_fair, 0, 10)` with base 8, slope 6.
    pub value_base_slope: (f64, f64),
    /// Weight of the nightly cleanliness sample (room state each morning; 1.0).
    pub cleanliness_morning_weight: f64,
    /// Scores at or below this, or at or above the second value, are "extreme" (5, 9.5).
    pub review_extreme_at: (f64, f64),
    /// Review chance shift per unit of review habit away from 0.5 (0.2). Not in the GDD.
    pub review_habit_slope: f64,
    /// Weight of a review older than `half_weight_after_days` (0.5).
    pub old_review_weight: f64,
    /// Tier thresholds (reviews, rating) for Trusted, Favourite, Local institution.
    pub tiers: [(u32, f64); 3],
    /// Minutes a review reply takes the host (15).
    pub reply_minutes: u32,
    /// A review scoring below this is "bad" for a calm reply (7). Not in the GDD.
    pub bad_review_below: f64,
    /// Acceptance change of a calm reply to a bad review (+0.02).
    pub calm_reply_effect: f64,
    /// Acceptance change of a defensive reply (−0.03).
    pub defensive_reply_effect: f64,
    /// Days a reply effect lasts (90).
    pub reply_effect_days: u32,
    /// A factor mean at or above this is a review highlight (8.5). Not in the GDD.
    pub highlight_at: f64,
    /// A factor mean at or below this is a review complaint (6). Not in the GDD.
    pub complaint_at: f64,
    /// Most tags on a review (3).
    pub max_tags: usize,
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
            peak_end_weight: 1.5,
            handled_refund: 0.5,
            comfort_bed: [7.0, 8.0, 9.2],
            comfort_no_bed: 4.0,
            comfort_decor: [0.0, 0.3, 0.6],
            bed_worn_below: 50.0,
            bed_worn_max_penalty: 2.0,
            hot_temp_c: 27.0,
            heatwave_no_ac_penalty: 2.0,
            hot_no_ac_penalty: 1.0,
            cold_temp_c: 5.0,
            cold_no_heating_penalty: 3.0,
            quiet_base: 9.0,
            quiet_insulation_slope: 2.0,
            quiet_other_guest_noise: 2.5,
            quiet_child_noise: 0.3,
            quiet_early_riser_noise: 1.0,
            quiet_event_noise: 0.5,
            quiet_soundproof_bonus: 2.0,
            quiet_noise_fact_at: 1.0,
            amen_base: 6.0,
            amen_en_suite: 1.5,
            amen_desk: 0.5,
            amen_bikes: 0.5,
            amen_wifi: (1.0, 0.0, -1.0),
            amen_plumbing_broken: 1.0,
            weak_wifi_floor: 2,
            location_tip_bonus: 0.5,
            location_tip_max: 1.5,
            value_base_slope: (8.0, 6.0),
            cleanliness_morning_weight: 1.0,
            review_extreme_at: (5.0, 9.5),
            review_habit_slope: 0.2,
            old_review_weight: 0.5,
            tiers: [(10, 8.0), (40, 8.8), (100, 9.2)],
            reply_minutes: 15,
            bad_review_below: 7.0,
            calm_reply_effect: 0.02,
            defensive_reply_effect: -0.03,
            reply_effect_days: 90,
            highlight_at: 8.5,
            complaint_at: 6.0,
            max_tags: 3,
        }
    }
}
