//! The event deck, decision cards and the storyteller. Owner: `sim-events`.
//! GDD: "Events, seasons and variation" (Event cards, The storyteller, difficulty).
//!
//! Cards are data (`sim-content/data/events.ron`). Effects are a closed enum so the
//! engine can apply them without code per card.

use crate::domain::house::HouseSystem;
use crate::domain::household::MemberRole;
use crate::ids::{BookingId, CardInstanceId};
use crate::money::Cents;
use crate::time::{Day, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Card decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Deck {
    /// Guest incidents and delights.
    Guests,
    /// House failures.
    House,
    /// Family events.
    Family,
    /// Neighbours and community.
    Community,
    /// Market shifts.
    Market,
    /// Regulation.
    Regulatory,
    /// Temptations.
    Temptations,
}

/// Difficulty (GDD table under "The storyteller").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Difficulty {
    /// Event rate ×0.7, 30% bad, fines ×0.5 with warnings, prior 8.5.
    Cosy,
    /// ×1.0, 45%, ×1.0, 8.0.
    Normal,
    /// ×1.2, 55%, ×1.0 no warnings, 7.5.
    Realistic,
}

/// A condition for a card to be drawable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Condition {
    /// At least one guest in the house.
    GuestsInHouse,
    /// Month in range (inclusive, may wrap).
    Months(u32, u32),
    /// Cash below an amount.
    CashBelow(Cents),
    /// Household harmony below.
    HarmonyBelow(f64),
    /// System condition below.
    SystemBelow(HouseSystem, f64),
    /// Rating at least.
    RatingAtLeast(f64),
    /// Day index at least (e.g. not in the first week).
    DayAtLeast(u32),
}

/// An effect of a choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Cash change.
    Cash(Cents),
    /// Harmony change for members with a role (or all if None).
    Harmony(Option<MemberRole>, f64),
    /// Host stress change.
    Stress(f64),
    /// Host energy change.
    Energy(f64),
    /// Neighbour goodwill change.
    Goodwill(f64),
    /// Municipality attitude change.
    Attitude(f64),
    /// Score delta on the affected stay (with a fact tag key for narration).
    StayDelta(f64),
    /// Close the affected (or first guest) room for days.
    CloseRoom(u32),
    /// Demand multiplier for days.
    Demand(f64, u32),
    /// System condition change (negative breaks things).
    System(HouseSystem, f64),
    /// Opens a neighbour complaint of a kind.
    Complaint(String),
    /// Triggers an inspection within days.
    Inspection(u32),
}

/// A risky outcome: with probability `p`, apply `effects` too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Risk {
    /// Chance, shown to the player as a risk level.
    pub p: f64,
    /// Extra effects if it happens.
    pub effects: Vec<Effect>,
}

/// One choice on a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardOption {
    /// Text key for the label (templates/narrator write the words).
    pub label: String,
    /// Fixed effects.
    pub effects: Vec<Effect>,
    /// Optional risk.
    pub risk: Option<Risk>,
}

/// An event card (data).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventCard {
    /// Stable key, e.g. `"guest_lockout"`.
    pub key: String,
    /// Deck.
    pub deck: Deck,
    /// Bad for the player (storyteller pacing).
    pub bad: bool,
    /// Base weight.
    pub weight: f64,
    /// Weight multipliers per season (winter, spring, summer, autumn).
    pub season_mult: [f64; 4],
    /// Cooldown in days.
    pub cooldown_days: u32,
    /// All must hold.
    pub conditions: Vec<Condition>,
    /// Two to four options. One option means a notification without a choice.
    pub options: Vec<CardOption>,
}

/// A drawn card waiting for (or resolved by) the player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardInstance {
    /// Id.
    pub id: CardInstanceId,
    /// Card key.
    pub card: String,
    /// Drawn at.
    pub drawn: Tick,
    /// Affected booking, if any.
    pub booking: Option<BookingId>,
    /// Chosen option, once resolved.
    pub chosen: Option<usize>,
    /// Auto-resolves with option 0 at this tick if the player does not choose.
    pub deadline: Tick,
}

/// Saved events state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventsState {
    /// Difficulty.
    pub difficulty: Difficulty,
    /// Pending (unresolved) cards. The UI auto-pauses while this is non-empty.
    pub pending: Vec<CardInstance>,
    /// Resolved cards (history).
    pub history: Vec<CardInstance>,
    /// Card key → day it can be drawn again.
    pub cooldowns: BTreeMap<String, Day>,
    /// Days of recent bad events (storyteller).
    pub recent_bad: Vec<Day>,
    /// Active demand modifiers (multiplier, last day).
    pub demand_mods: Vec<(f64, Day)>,
}

impl Default for EventsState {
    fn default() -> Self {
        EventsState {
            difficulty: Difficulty::Normal,
            pending: Vec::new(),
            history: Vec::new(),
            cooldowns: BTreeMap::new(),
            recent_bad: Vec::new(),
            demand_mods: Vec::new(),
        }
    }
}

/// Player commands for events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EventsCommand {
    /// Choose an option on a pending card.
    Choose {
        /// Card instance.
        card: CardInstanceId,
        /// Option index.
        option: usize,
    },
}

/// Events emitted by the event deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EventsEvent {
    /// A card was drawn.
    CardDrawn(CardInstanceId),
    /// A card was resolved; `risk_hit` if the risky outcome happened.
    CardResolved {
        /// Card.
        card: CardInstanceId,
        /// Option.
        option: usize,
        /// Risk happened.
        risk_hit: bool,
    },
}

/// Events tuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EventsTuning {
    /// Target notable events per day (1 per 4–6 days ≈ 0.2).
    pub base_rate_per_day: f64,
    /// Per difficulty (Cosy, Normal, Realistic): rate mult, bad share, fine mult.
    pub difficulty: [(f64, f64, f64); 3],
    /// After this many bad events in 7 days, bad cards get half weight for a week.
    pub bad_streak: u32,
    /// Weight multiplier for costly house failures when cash is low.
    pub low_cash_failure_mult: f64,
    /// Hours before an unanswered card auto-resolves.
    pub card_deadline_hours: u32,
}

impl Default for EventsTuning {
    fn default() -> Self {
        EventsTuning {
            base_rate_per_day: 0.2,
            difficulty: [(0.7, 0.30, 0.5), (1.0, 0.45, 1.0), (1.2, 0.55, 1.0)],
            bad_streak: 2,
            low_cash_failure_mult: 0.7,
            card_deadline_hours: 48,
        }
    }
}
