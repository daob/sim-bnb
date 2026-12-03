//! Guests, booking requests and bookings. Owner: `sim-demand`.
//! GDD: "Demand and booking model", "Guests, satisfaction and reviews" (archetypes,
//! attraction wishlists, pre-arrival messaging, warn about big attractions).

use crate::ids::{BookingId, GuestId, NarrationId, RequestId, RoomId};
use crate::money::Cents;
use crate::time::{Day, Tick};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The nine guest archetypes (GDD table "Archetypes (Diemen mix)").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Archetype {
    /// City sightseers, 28%.
    CitySightseer,
    /// Event-goers, 14% (spikes on event nights).
    EventGoer,
    /// Business travellers, 12%.
    Business,
    /// Visiting family, 10%.
    VisitingFamily,
    /// Science Park visitors, 8%.
    SciencePark,
    /// Romantic getaways, 8%.
    Romantic,
    /// Cyclists and nature lovers, 7%.
    Cyclist,
    /// Budget travellers, 8%.
    Budget,
    /// Long-stay movers, 5%.
    LongStay,
}

impl Archetype {
    /// All archetypes in table order.
    pub const ALL: [Archetype; 9] = [
        Archetype::CitySightseer,
        Archetype::EventGoer,
        Archetype::Business,
        Archetype::VisitingFamily,
        Archetype::SciencePark,
        Archetype::Romantic,
        Archetype::Cyclist,
        Archetype::Budget,
        Archetype::LongStay,
    ];
}

/// Price segment, sets the reference price P_ref.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Segment {
    /// P_ref €75.
    Budget,
    /// P_ref €105.
    Standard,
    /// P_ref €140.
    Comfort,
}

/// Sales channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Channel {
    /// Big platform A (V 1.0, 15% fee).
    PlatformA,
    /// Big platform B (V 0.7, 3% host fee + guest fee).
    PlatformB,
    /// Own website (2.5% payment fee).
    OwnWebsite,
    /// Host-network referrals (0% fee, event-driven).
    HostNetwork,
}

/// Cancellation policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CancellationPolicy {
    /// ×1.10 acceptance, 12% cancel.
    Flexible,
    /// ×1.00, 7% cancel, 50% within 5 days.
    Moderate,
    /// ×0.85, 3% cancel, 100% within 14 days.
    Strict,
}

/// Language a guest writes in (for narration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Lang {
    /// English.
    En,
    /// Dutch.
    Nl,
    /// German.
    De,
    /// French.
    Fr,
}

/// Hidden guest traits, each 0–1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GuestTraits {
    /// How much they talk (messages, breakfast chat).
    pub chattiness: f64,
    /// How tidy they leave the room.
    pub tidiness: f64,
    /// How much noise they make.
    pub noise: f64,
    /// How picky they are (raises score noise).
    pub pickiness: f64,
    /// Propensity to write a review.
    pub review_habit: f64,
}

/// A special need the host may have to meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SpecialNeed {
    /// Vegetarian, vegan, gluten-free…
    Diet,
    /// Allergy (cat allergy matters).
    Allergy,
    /// Mobility (stairs to the attic).
    Mobility,
    /// Travels with a pet.
    Pet,
}

/// Must-see places on a guest's wishlist (GDD table "Why they come").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Attraction {
    /// Amsterdam centre and canals.
    CentreCanals,
    /// Rijksmuseum.
    Rijksmuseum,
    /// Van Gogh Museum (timed tickets).
    VanGogh,
    /// Anne Frank House (book 4–6 weeks ahead in peak).
    AnneFrank,
    /// Keukenhof (mid-March to mid-May only).
    Keukenhof,
    /// Zaanse Schans.
    ZaanseSchans,
    /// ArenA, Ziggo Dome, AFAS Live.
    ConcertVenues,
    /// Diemerpark, IJmeer, Muiden castle.
    DiemerparkMuiden,
}

impl Attraction {
    /// All attractions in table order.
    pub const ALL: [Attraction; 8] = [
        Attraction::CentreCanals,
        Attraction::Rijksmuseum,
        Attraction::VanGogh,
        Attraction::AnneFrank,
        Attraction::Keukenhof,
        Attraction::ZaanseSchans,
        Attraction::ConcertVenues,
        Attraction::DiemerparkMuiden,
    ];
}

impl Lang {
    /// All languages, in [`DemandTuning::lang_shares`] order.
    pub const ALL: [Lang; 4] = [Lang::En, Lang::Nl, Lang::De, Lang::Fr];
}

impl Segment {
    /// Index into [`DemandTuning::p_ref`] (budget, standard, comfort).
    pub fn index(self) -> usize {
        self as usize
    }
}

impl CancellationPolicy {
    /// Index into [`DemandTuning::policies`] (flexible, moderate, strict).
    pub fn index(self) -> usize {
        self as usize
    }
}

/// One guest. Fixed at request time by the seed, so a guest is the same on every replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guest {
    /// Id.
    pub id: GuestId,
    /// First name (from a names table in sim-content; the narrator may use only this name).
    pub first_name: String,
    /// Archetype.
    pub archetype: Archetype,
    /// Segment.
    pub segment: Segment,
    /// Language.
    pub lang: Lang,
    /// Party size including the guest (1–4; requests above the cap are refused).
    pub party: u8,
    /// Hidden traits.
    pub traits: GuestTraits,
    /// Optional special need.
    pub need: Option<SpecialNeed>,
    /// One to three wishlist attractions.
    pub wishlist: Vec<Attraction>,
    /// True once the host knows the wishlist (via messages or at check-in).
    pub wishlist_known: bool,
    /// About 3% of guests are "difficult" and draw from the incident deck.
    pub difficult: bool,
    /// Earlier visit, if this is a repeat guest.
    pub repeat_of: Option<GuestId>,
}

/// A booking request waiting for the player (or auto-accept rules).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookingRequest {
    /// Id.
    pub id: RequestId,
    /// The guest who asks (already in [`DemandState::guests`]).
    pub guest: GuestId,
    /// Requested room.
    pub room: RoomId,
    /// First night.
    pub arrival: Day,
    /// Number of nights.
    pub nights: u32,
    /// Channel it came through.
    pub channel: Channel,
    /// Price per night as quoted (weekday/weekend prices differ), index 0 = arrival night.
    pub prices: Vec<Cents>,
    /// Guest's willingness to pay per night (hidden from the UI; used for counter-offers).
    pub wtp: Cents,
    /// When the request lapses if not answered.
    pub expires: Tick,
}

/// Booking lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BookingStatus {
    /// Confirmed, guest not yet arrived.
    Confirmed,
    /// Guest is in the house.
    CheckedIn,
    /// Stay finished.
    CheckedOut,
    /// Cancelled by the guest; `late` if inside the policy window.
    Cancelled {
        /// Inside the late-cancel window.
        late: bool,
    },
    /// Guest did not show up.
    NoShow,
    /// Cancelled by the host (double booking, closed room…).
    HostCancelled,
}

/// What a pre-arrival message is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MessageTopic {
    /// Where to park.
    Parking,
    /// Arriving late.
    LateArrival,
    /// Diet or allergy.
    Diet,
    /// Plans and wishes (reveals the wishlist when answered).
    Plans,
    /// Small talk.
    SmallTalk,
}

/// How the host answered a message (GDD "Pre-arrival messaging").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplyStyle {
    /// Personal reply within 12 h: cancel ×0.6, Host +0.3.
    Personal,
    /// Saved reply (after 20 stays): cancel ×0.8, Host +0.1.
    Saved,
}

/// A message from the guest before arrival.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuestMessage {
    /// When it arrived.
    pub at: Tick,
    /// Topic.
    pub topic: MessageTopic,
    /// How and when it was answered.
    pub reply: Option<(ReplyStyle, Tick)>,
    /// Narration request for the message text.
    #[serde(default)]
    pub narration: Option<NarrationId>,
}

impl MessageTopic {
    /// All topics, in [`DemandTuning::message_topic_weights`] order.
    pub const ALL: [MessageTopic; 5] = [
        MessageTopic::Parking,
        MessageTopic::LateArrival,
        MessageTopic::Diet,
        MessageTopic::Plans,
        MessageTopic::SmallTalk,
    ];
}

/// A scheduled step in a booking's life (DEM-2). Variants are in the order they happen on
/// one tick, so the agenda runs an arrival before the fallback check-in at the same tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LifecycleStep {
    /// Roll the guest's cancellation (the draw was fixed at booking time).
    CancelCheck,
    /// A pre-arrival message arrives.
    Message(MessageTopic),
    /// 00:00 on arrival day: no-show roll, then `ArrivalDue`.
    ArrivalDay,
    /// 23:00 on arrival day: check in a guest still `Confirmed` (adds `CheckInWait`).
    FallbackCheckIn,
    /// 00:00 on departure day: `DepartureDue`.
    DepartureDay,
    /// 11:00 on departure day: `CheckedIn` → `CheckedOut`.
    CheckOut,
}

/// Draws and progress DEM-2 keeps for a live booking (removed when the booking ends).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookingPlan {
    /// Uniform draw fixed at booking time; the guest cancels if it is below the effective
    /// cancel rate (policy rate × reply multiplier) at the cancel check.
    pub cancel_u: f64,
    /// Uniform draw fixed at booking time; a no-show if below the no-show rate.
    pub no_show_u: f64,
    /// Checked in by the 23:00 fallback (adds `CheckInWait`); `None` until checked in.
    pub fallback: Option<bool>,
    /// Check-in notes (reply effects, ticket outcome) were added to the open stay.
    pub notes_done: bool,
}

impl BookingPlan {
    /// A plan that never cancels, never no-shows and sends no messages (bookings that did
    /// not come through the inbox).
    pub fn inert() -> Self {
        BookingPlan {
            cancel_u: 1.0,
            no_show_u: 1.0,
            fallback: None,
            notes_done: false,
        }
    }
}

/// A confirmed booking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Booking {
    /// Id.
    pub id: BookingId,
    /// Request it came from.
    pub request: RequestId,
    /// Guest.
    pub guest: GuestId,
    /// Room.
    pub room: RoomId,
    /// First night.
    pub arrival: Day,
    /// Nights.
    pub nights: u32,
    /// Party size.
    pub party: u8,
    /// Channel.
    pub channel: Channel,
    /// Agreed price per night, index 0 = arrival night (VAT-inclusive when off KOR).
    pub prices: Vec<Cents>,
    /// Extras sold for this stay (bike hire, late checkout), the GDD's E term.
    pub extras: Cents,
    /// Policy at booking time.
    pub policy: CancellationPolicy,
    /// Status.
    pub status: BookingStatus,
    /// Pre-arrival messages.
    pub messages: Vec<GuestMessage>,
    /// Day the host sent an attraction-ticket warning, if any.
    pub ticket_warning: Option<Day>,
    /// Host asked politely for a review at checkout.
    pub review_asked: bool,
}

impl Booking {
    /// Day of departure (morning after the last night).
    pub fn departure(&self) -> Day {
        self.arrival.plus(self.nights)
    }
    /// True if the guest sleeps in the house on the night starting `day`.
    pub fn covers_night(&self, day: Day) -> bool {
        day >= self.arrival && day < self.departure()
    }
    /// True if the booking holds a bed on the night of `day`: it covers the night and is
    /// `Confirmed` or `CheckedIn` (see [`DemandState::in_house_on`]).
    pub fn holds_night(&self, day: Day) -> bool {
        matches!(
            self.status,
            BookingStatus::Confirmed | BookingStatus::CheckedIn
        ) && self.covers_night(day)
    }
    /// Price of the night starting `day`, if the booking covers it.
    pub fn price_on(&self, day: Day) -> Option<Cents> {
        if !self.covers_night(day) {
            return None;
        }
        self.prices
            .get(self.arrival.days_until(day) as usize)
            .copied()
    }
    /// Total room price (all nights, without extras).
    pub fn total(&self) -> Cents {
        self.prices.iter().copied().sum()
    }
    /// Average nightly price (for value scoring and display).
    pub fn average_nightly(&self) -> Cents {
        if self.prices.is_empty() {
            Cents::ZERO
        } else {
            Cents(self.total().0 / self.prices.len() as i64)
        }
    }
}

/// Per-room price settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomPricing {
    /// Nightly price Sun–Thu.
    pub nightly: Cents,
    /// Optional Fri/Sat price.
    pub weekend: Option<Cents>,
    /// Minimum stay in nights.
    pub min_stay: u32,
    /// Room is open for bookings.
    pub open: bool,
}

/// A listing on one channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelListing {
    /// Listed now.
    pub listed: bool,
    /// Day first listed (for the new-listing boost).
    pub since: Option<Day>,
}

/// Saved demand state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemandState {
    /// All guests ever seen.
    pub guests: BTreeMap<GuestId, Guest>,
    /// Open requests.
    pub requests: Vec<BookingRequest>,
    /// All bookings.
    pub bookings: BTreeMap<BookingId, Booking>,
    /// Prices per guest room.
    pub pricing: BTreeMap<RoomId, RoomPricing>,
    /// Blocked (room, night) pairs.
    pub blocked: BTreeSet<(RoomId, Day)>,
    /// Channel listings.
    pub channels: BTreeMap<Channel, ChannelListing>,
    /// Current cancellation policy.
    pub policy: CancellationPolicy,
    /// Own website level 0–5.
    pub website_level: u8,
    /// Own-website visibility, 0.05 → 0.6.
    pub website_visibility: f64,
    /// Channel manager subscribed (no double bookings).
    pub channel_manager: bool,
    /// Card on file turns no-shows into paid nights.
    pub card_on_file: bool,
    /// Listing says "cat in the house".
    pub cat_disclosed: bool,
    /// Lifecycle plans of live bookings (DEM-2).
    #[serde(default)]
    pub plans: BTreeMap<BookingId, BookingPlan>,
    /// Scheduled lifecycle steps, run in (tick, booking, step) order.
    #[serde(default)]
    pub agenda: BTreeSet<(Tick, BookingId, LifecycleStep)>,
    /// Bookings due today and not yet checked in.
    #[serde(default)]
    pub arriving: BTreeSet<BookingId>,
    /// Checked-in bookings whose check-in notes wait for the stay record to open.
    #[serde(default)]
    pub notes_due: BTreeSet<BookingId>,
    /// Reviewed bookings already rolled for a repeat visit.
    #[serde(default)]
    pub repeat_rolled: BTreeSet<BookingId>,
    /// Repeat visits to come: (day the guest asks, earlier guest).
    #[serde(default)]
    pub repeat_due: BTreeSet<(Day, GuestId)>,
    /// Instant-book rules: requests that match are accepted at once.
    #[serde(default)]
    pub instant_book: InstantBook,
}

/// Instant-book rules (GDD "Pacing: rules, not clicks"). A request that matches is booked
/// at once, without the player; the rest wait in the inbox. Instant book makes the listing
/// more visible ([`DemandTuning::instant_book_visibility`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InstantBook {
    /// On.
    pub enabled: bool,
    /// Largest party accepted automatically.
    pub max_party: u8,
    /// Fewest nights accepted automatically (on top of the room's minimum stay).
    pub min_nights: u32,
    /// Most nights accepted automatically.
    pub max_nights: u32,
}

impl Default for InstantBook {
    fn default() -> Self {
        InstantBook {
            enabled: false,
            max_party: 4,
            min_nights: 1,
            max_nights: 14,
        }
    }
}

impl InstantBook {
    /// True if a request for `party` guests and `nights` nights is booked automatically.
    pub fn accepts(&self, party: u8, nights: u32) -> bool {
        self.enabled
            && party <= self.max_party
            && nights >= self.min_nights
            && nights <= self.max_nights
    }
}

impl Default for DemandState {
    fn default() -> Self {
        DemandState {
            guests: BTreeMap::new(),
            requests: Vec::new(),
            bookings: BTreeMap::new(),
            pricing: BTreeMap::new(),
            blocked: BTreeSet::new(),
            channels: BTreeMap::new(),
            policy: CancellationPolicy::Moderate,
            website_level: 0,
            website_visibility: 0.05,
            channel_manager: false,
            card_on_file: false,
            cat_disclosed: false,
            plans: BTreeMap::new(),
            agenda: BTreeSet::new(),
            arriving: BTreeSet::new(),
            notes_due: BTreeSet::new(),
            repeat_rolled: BTreeSet::new(),
            repeat_due: BTreeSet::new(),
            instant_book: InstantBook::default(),
        }
    }
}

impl DemandState {
    /// The one shared definition of "guests in the house on the night of `day`": bookings
    /// that cover the night and are `CheckedIn`, or still `Confirmed` (arriving that day,
    /// or arriving later when `day` is in the future). Cancelled, no-show, host-cancelled
    /// and checked-out bookings never count. DEM-2 resolves every `Confirmed` booking by
    /// 23:00 on its arrival day (no-show or check-in), so for today and earlier a counted
    /// `Confirmed` booking is always one arriving that day. Use this (or [`Self::guests_on`])
    /// for the guest cap, household privacy, event conditions and anything else that asks
    /// who is staying; use `status == CheckedIn` only for things that need the guest to be
    /// physically present now (revenue, wear).
    pub fn in_house_on(&self, day: Day) -> impl Iterator<Item = &Booking> {
        self.bookings.values().filter(move |b| b.holds_night(day))
    }
    /// Total guests sleeping in the house on the night of `day` (for the 4-guest cap).
    pub fn guests_on(&self, day: Day) -> u32 {
        self.in_house_on(day).map(|b| b.party as u32).sum()
    }
    /// True if a live booking (confirmed or checked in) holds `room` on the night of `day`.
    pub fn room_taken_on(&self, room: RoomId, day: Day) -> bool {
        self.in_house_on(day).any(|b| b.room == room)
    }
    /// True if the player blocked `room` on the night of `day`.
    pub fn is_blocked(&self, room: RoomId, day: Day) -> bool {
        self.blocked.contains(&(room, day))
    }
    /// Open request by id.
    pub fn request(&self, id: RequestId) -> Option<&BookingRequest> {
        self.requests.iter().find(|r| r.id == id)
    }
}

/// Player commands for demand and bookings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DemandCommand {
    /// Set nightly and optional weekend price for a room.
    SetPrice {
        /// Room.
        room: RoomId,
        /// Sun–Thu price.
        nightly: Cents,
        /// Fri/Sat price.
        weekend: Option<Cents>,
    },
    /// Set the minimum stay.
    SetMinStay {
        /// Room.
        room: RoomId,
        /// Nights.
        nights: u32,
    },
    /// Open or close a room for new bookings.
    SetRoomOpen {
        /// Room.
        room: RoomId,
        /// Open.
        open: bool,
    },
    /// Block a range of nights (inclusive).
    BlockNights {
        /// Room.
        room: RoomId,
        /// First night.
        from: Day,
        /// Last night.
        to: Day,
    },
    /// Unblock a range of nights (inclusive).
    UnblockNights {
        /// Room.
        room: RoomId,
        /// First night.
        from: Day,
        /// Last night.
        to: Day,
    },
    /// Change the cancellation policy for new bookings.
    SetCancellationPolicy(CancellationPolicy),
    /// List or delist on a channel.
    SetChannelListed {
        /// Channel.
        channel: Channel,
        /// Listed.
        listed: bool,
    },
    /// Subscribe to or stop the channel manager.
    SetChannelManager(bool),
    /// Improve the own website one level.
    UpgradeWebsite,
    /// Accept a request.
    Accept(RequestId),
    /// Decline a request.
    Decline(RequestId),
    /// Counter-offer a lower nightly price.
    CounterOffer {
        /// Request.
        request: RequestId,
        /// Offered nightly price.
        nightly: Cents,
    },
    /// Reply to the oldest unanswered message on a booking.
    ReplyToMessage {
        /// Booking.
        booking: BookingId,
        /// Style.
        style: ReplyStyle,
    },
    /// Send the "book your tickets early" tip.
    SendTicketWarning(BookingId),
    /// Toggle "cat in the house" on the listing.
    SetCatDisclosed(bool),
    /// Set the instant-book rules.
    SetInstantBook(InstantBook),
}

/// Events emitted by demand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DemandEvent {
    /// New request in the inbox.
    RequestReceived(RequestId),
    /// Request lapsed.
    RequestExpired(RequestId),
    /// Guest turned down a counter-offer.
    CounterRejected(RequestId),
    /// Booking confirmed.
    BookingConfirmed(BookingId),
    /// Guest cancelled.
    BookingCancelled {
        /// Booking.
        booking: BookingId,
        /// Inside the late window.
        late: bool,
    },
    /// Guest did not show.
    NoShow(BookingId),
    /// A guest is due to arrive today.
    ArrivalDue(BookingId),
    /// A guest is due to leave today.
    DepartureDue(BookingId),
    /// A pre-arrival message arrived.
    MessageReceived(BookingId),
    /// Two channels sold the same night.
    DoubleBooking {
        /// The booking that has to be moved or cancelled.
        booking: BookingId,
    },
    /// A booking moved to another room (closed room or double booking).
    BookingMoved {
        /// Booking.
        booking: BookingId,
        /// Old room.
        from: RoomId,
        /// New room.
        to: RoomId,
    },
    /// The host had to cancel a booking.
    HostCancelled {
        /// Booking.
        booking: BookingId,
        /// Reason key (`"room_closed"`, `"double_booking"`).
        reason: String,
    },
    /// DEM-2 checked a guest in at 23:00 because nobody did it earlier.
    LateCheckIn(BookingId),
    /// A guest checked out (11:00 on departure day, or early because the room closed).
    CheckedOut(BookingId),
    /// Host minutes spent on a message reply or ticket tip (already logged as admin work).
    HostMessageWork {
        /// Booking.
        booking: BookingId,
        /// Minutes.
        minutes: u32,
    },
    /// A noisy guest drew a neighbour complaint.
    NoiseComplaint(BookingId),
    /// A guest missed a ticketed attraction.
    MissedAttraction(BookingId),
}

/// Per-archetype generation table row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchetypeSpec {
    /// Archetype.
    pub archetype: Archetype,
    /// Base share of requests.
    pub share: f64,
    /// Party size range (inclusive).
    pub party: (u8, u8),
    /// Stay length range in nights (inclusive).
    pub nights: (u32, u32),
    /// Lead time range in days (inclusive).
    pub lead_days: (u32, u32),
    /// Price segment.
    pub segment: Segment,
}

/// Per-channel table row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelSpec {
    /// Channel.
    pub channel: Channel,
    /// Visibility V.
    pub visibility: f64,
    /// Host fee in basis points.
    pub fee_bp: i64,
    /// Acceptance multiplier (guest fee on platform B lowers it).
    pub acceptance_mult: f64,
}

/// Demand tuning (GDD "Demand and booking model").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DemandTuning {
    /// Base request rate per open room per day (1.1).
    pub base_rate: f64,
    /// S_month, Jan..Dec.
    pub month_mult: [f64; 12],
    /// W_weekday, Mon..Sun.
    pub weekday_mult: [f64; 7],
    /// Rating slope in Λ (0.12).
    pub rating_slope: f64,
    /// Rating slope in WTP (0.06).
    pub wtp_rating_slope: f64,
    /// Log-sd of WTP (0.2).
    pub wtp_sigma: f64,
    /// P_ref per segment (budget, standard, comfort).
    pub p_ref: [Cents; 3],
    /// Archetype table.
    pub archetypes: Vec<ArchetypeSpec>,
    /// Channel table.
    pub channels: Vec<ChannelSpec>,
    /// New-listing boost on platform A (×1.3 for 30 days).
    pub new_listing_boost: f64,
    /// New-listing boost length.
    pub new_listing_days: u32,
    /// (acceptance multiplier, cancel rate, late window days, late payout share) per policy.
    pub policies: [(f64, f64, u32, f64); 3],
    /// No-show rate.
    pub no_show_rate: f64,
    /// Double-booking chance per extra channel without a channel manager.
    pub double_booking_per_channel: f64,
    /// Max guests at once (Diemen rule; enforced at the request step).
    pub max_guests: u32,
    /// Hours a request stays open.
    pub request_ttl_hours: u32,
    /// Request-rate multiplier while instant book is on (platforms rank instant-book
    /// listings higher). Not a GDD number; pacing rebalance.
    pub instant_book_visibility: f64,
    /// Rating clamp for Λ and WTP (6–10).
    pub rating_range: (f64, f64),
    /// Event-goer share is multiplied by E^this on event nights (then shares are renormalised).
    pub event_goer_event_exp: f64,
    /// Language shares (En, Nl, De, Fr). Not in the GDD; placeholder mix.
    pub lang_shares: [f64; 4],
    /// Chance of each special need (checked in order; at most one). GDD gives no numbers.
    pub need_chances: Vec<(SpecialNeed, f64)>,
    /// Share of "difficult" guests (GDD: about 3%).
    pub difficult_share: f64,
    /// Wishlist size range (GDD: 1–3).
    pub wishlist_len: (u8, u8),
    /// Wishlist weights per archetype, in [`Attraction::ALL`] order.
    pub wishlist_weights: Vec<(Archetype, [f64; 8])>,
    /// Keukenhof season, (month, day) first and last day inclusive (mid-March to mid-May).
    pub keukenhof_season: ((u32, u32), (u32, u32)),
    /// Minimum stay for a newly priced room.
    pub default_min_stay: u32,
    /// Own-website visibility gained per website level (0.05 → 0.6 over 5 levels).
    pub website_visibility_per_level: f64,
    /// Highest website level.
    pub website_max_level: u8,
    /// Own-website visibility ceiling (0.6).
    pub website_visibility_max: f64,
    /// Longest range one block/unblock command may cover (sanity guard).
    pub max_block_nights: u32,
    /// Hour of the 23:00 fallback check-in on arrival day.
    pub fallback_checkin_hour: u32,
    /// Hour of check-out on departure day (11:00).
    pub checkout_hour: u32,
    /// Start of the arrival window (15:00); cancellations and messages come before it.
    pub arrival_window_hour: u32,
    /// Stay incident for a guest checked in only by the fallback (`CheckInWait`). The GDD
    /// gives incidents −0.5 … −3; this is a placeholder inside that range.
    pub checkin_wait_delta: f64,
    /// Most pre-arrival messages per guest (GDD: 0–4 by chattiness).
    pub max_messages: u32,
    /// Topic weights in [`MessageTopic::ALL`] order (Diet only for diet/allergy guests).
    /// Not in the GDD.
    pub message_topic_weights: [f64; 5],
    /// A personal reply within this many hours counts as personal (12).
    pub reply_personal_hours: u32,
    /// A reply later than this, or no reply by then, counts as slow (24).
    pub reply_slow_hours: u32,
    /// Cancel-rate multiplier for personal, saved and slow replies (×0.6, ×0.8, ×1.3).
    pub reply_cancel_mult: [f64; 3],
    /// Host stay note at check-in for personal, saved and slow replies (+0.3, +0.1, −0.3).
    pub reply_host_delta: [f64; 3],
    /// Minutes for a personal reply (5–10).
    pub reply_minutes_personal: (u32, u32),
    /// Minutes for a saved reply (2).
    pub reply_minutes_saved: u32,
    /// Completed stays before saved replies unlock (20).
    pub saved_replies_after_stays: u32,
    /// Attractions whose tickets must be booked ahead in peak season.
    pub ticket_attractions: Vec<Attraction>,
    /// Minutes for a ticket tip (2).
    pub ticket_warning_minutes: u32,
    /// A tip this many days or more before arrival counts as early (4 weeks).
    pub ticket_early_days: u32,
    /// Miss-out chance: warned early, warned late, not warned in peak, not warned off-peak
    /// (5%, 25%, 50%, 15%).
    pub ticket_miss: [f64; 4],
    /// Delight for an early tip when the guest gets in (+0.2 "thoughtful host").
    pub ticket_tip_delta: f64,
    /// Incident when an unwarned guest misses out (−0.5).
    pub missed_attraction_delta: f64,
    /// Delight when the host knew the wishlist before arrival and gave a local tip for it
    /// (GDD "Why they come": a wish fulfilled with the host's help is a delight; delights
    /// are +0.3–1). The tip also counts toward the Location factor. 0.3.
    pub local_tip_delta: f64,
    /// Peak ticket season, (month, day) first and last day inclusive (Keukenhof season,
    /// summer, Christmas holidays). Windows may wrap over the new year.
    pub ticket_peak_windows: Vec<((u32, u32), (u32, u32))>,
    /// Score from which a guest may come back (9).
    pub repeat_min_score: f64,
    /// Chance such a guest rebooks (15%).
    pub repeat_chance: f64,
    /// The repeat request comes within this many days (18 months).
    pub repeat_within_days: u32,
    /// Own-website visibility per guest scoring 9+ (+0.01).
    pub repeat_website_bonus: f64,
    /// Guests with a noise trait at or above this can draw complaints. Not in the GDD.
    pub noise_complaint_threshold: f64,
    /// Nightly complaint chance per unit of noise trait. Not in the GDD.
    pub noise_complaint_chance: f64,
    /// Event-goers on an event night multiply the chance by this ("return at 1 a.m.").
    pub noise_event_goer_mult: f64,
    /// Neighbour goodwill lost per noise complaint. Not in the GDD.
    pub noise_goodwill_loss: f64,
}

impl Default for DemandTuning {
    fn default() -> Self {
        use Archetype::*;
        let a = |archetype, share, party, nights, lead_days, segment| ArchetypeSpec {
            archetype,
            share,
            party,
            nights,
            lead_days,
            segment,
        };
        DemandTuning {
            base_rate: 1.1,
            month_mult: [
                0.55, 0.60, 0.85, 1.15, 1.20, 1.20, 1.30, 1.30, 1.15, 1.00, 0.70, 0.80,
            ],
            weekday_mult: [0.8, 0.8, 0.8, 0.8, 1.25, 1.35, 0.7],
            rating_slope: 0.12,
            wtp_rating_slope: 0.06,
            wtp_sigma: 0.2,
            p_ref: [Cents::euros(75), Cents::euros(105), Cents::euros(140)],
            archetypes: vec![
                a(
                    CitySightseer,
                    0.28,
                    (2, 2),
                    (2, 4),
                    (21, 56),
                    Segment::Standard,
                ),
                a(EventGoer, 0.14, (2, 4), (1, 1), (7, 84), Segment::Budget),
                a(Business, 0.12, (1, 1), (1, 3), (3, 14), Segment::Standard),
                a(
                    VisitingFamily,
                    0.10,
                    (2, 4),
                    (3, 7),
                    (28, 84),
                    Segment::Standard,
                ),
                a(
                    SciencePark,
                    0.08,
                    (1, 2),
                    (2, 7),
                    (14, 42),
                    Segment::Standard,
                ),
                a(Romantic, 0.08, (2, 2), (2, 2), (14, 56), Segment::Comfort),
                a(Cyclist, 0.07, (2, 2), (1, 2), (0, 7), Segment::Budget),
                a(Budget, 0.08, (1, 2), (2, 3), (0, 14), Segment::Budget),
                a(LongStay, 0.05, (1, 1), (7, 28), (7, 28), Segment::Budget),
            ],
            channels: vec![
                ChannelSpec {
                    channel: Channel::PlatformA,
                    visibility: 1.0,
                    fee_bp: 1500,
                    acceptance_mult: 1.0,
                },
                ChannelSpec {
                    channel: Channel::PlatformB,
                    visibility: 0.7,
                    fee_bp: 300,
                    acceptance_mult: 0.9,
                },
                ChannelSpec {
                    channel: Channel::OwnWebsite,
                    visibility: 0.05,
                    fee_bp: 250,
                    acceptance_mult: 1.0,
                },
                ChannelSpec {
                    channel: Channel::HostNetwork,
                    visibility: 0.0,
                    fee_bp: 0,
                    acceptance_mult: 1.0,
                },
            ],
            new_listing_boost: 1.3,
            new_listing_days: 30,
            policies: [
                (1.10, 0.12, 0, 0.0),
                (1.0, 0.07, 5, 0.5),
                (0.85, 0.03, 14, 1.0),
            ],
            no_show_rate: 0.02,
            double_booking_per_channel: 0.02,
            max_guests: 4,
            request_ttl_hours: 24,
            instant_book_visibility: 1.15,
            rating_range: (6.0, 10.0),
            event_goer_event_exp: 1.0,
            lang_shares: [0.45, 0.25, 0.18, 0.12],
            need_chances: vec![
                (SpecialNeed::Diet, 0.10),
                (SpecialNeed::Allergy, 0.04),
                (SpecialNeed::Mobility, 0.02),
                (SpecialNeed::Pet, 0.02),
            ],
            difficult_share: 0.03,
            wishlist_len: (1, 3),
            // Centre, Rijks, Van Gogh, Anne Frank, Keukenhof, Zaanse Schans, venues, Diemerpark.
            wishlist_weights: vec![
                (CitySightseer, [3.0, 2.0, 2.0, 2.0, 1.5, 1.0, 0.1, 0.3]),
                (EventGoer, [1.0, 0.2, 0.2, 0.2, 0.1, 0.1, 4.0, 0.1]),
                (Business, [1.5, 0.5, 0.3, 0.2, 0.1, 0.1, 0.2, 0.3]),
                (VisitingFamily, [1.5, 0.5, 0.5, 1.5, 0.7, 1.5, 0.2, 1.5]),
                (SciencePark, [1.5, 1.5, 0.7, 0.5, 0.3, 0.3, 0.1, 0.3]),
                (Romantic, [2.0, 1.5, 1.5, 0.7, 1.5, 0.5, 0.2, 0.5]),
                (Cyclist, [1.0, 0.3, 0.3, 0.2, 0.7, 0.7, 0.1, 3.0]),
                (Budget, [3.0, 0.7, 0.7, 0.7, 0.3, 0.5, 0.3, 0.3]),
                (LongStay, [1.5, 0.5, 0.5, 0.5, 0.2, 0.3, 0.1, 0.7]),
            ],
            keukenhof_season: ((3, 15), (5, 15)),
            default_min_stay: 1,
            website_visibility_per_level: 0.11,
            website_max_level: 5,
            website_visibility_max: 0.6,
            max_block_nights: 366,
            fallback_checkin_hour: 23,
            checkout_hour: 11,
            arrival_window_hour: 15,
            checkin_wait_delta: -1.0,
            max_messages: 4,
            message_topic_weights: [1.0, 1.0, 1.0, 2.0, 1.5],
            reply_personal_hours: 12,
            reply_slow_hours: 24,
            reply_cancel_mult: [0.6, 0.8, 1.3],
            reply_host_delta: [0.3, 0.1, -0.3],
            reply_minutes_personal: (5, 10),
            reply_minutes_saved: 2,
            saved_replies_after_stays: 20,
            ticket_attractions: vec![
                Attraction::VanGogh,
                Attraction::AnneFrank,
                Attraction::Keukenhof,
            ],
            ticket_warning_minutes: 2,
            ticket_early_days: 28,
            ticket_miss: [0.05, 0.25, 0.50, 0.15],
            ticket_tip_delta: 0.2,
            missed_attraction_delta: -0.5,
            local_tip_delta: 0.3,
            ticket_peak_windows: vec![((3, 15), (5, 15)), ((7, 1), (8, 31)), ((12, 20), (1, 6))],
            repeat_min_score: 9.0,
            repeat_chance: 0.15,
            repeat_within_days: 548,
            repeat_website_bonus: 0.01,
            noise_complaint_threshold: 0.8,
            noise_complaint_chance: 0.05,
            noise_event_goer_mult: 2.0,
            noise_goodwill_loss: 3.0,
        }
    }
}
