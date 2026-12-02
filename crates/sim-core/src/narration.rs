//! Narration requests: the facts-only "cards" the simulation hands to the narrator.
//!
//! The simulation decides everything in a card. The narrator (LLM or template) only turns
//! the card into words, and its output never flows back into [`World`](crate::World).
//! Cards contain only enums, numbers and strings from data tables, never player free text.

use crate::domain::calendar::Season;
use crate::domain::guests::{Archetype, Attraction, Lang, MessageTopic};
use crate::domain::household::{MemberRole, Need};
use crate::domain::stay::FactTag;
use crate::ids::{BookingId, GuestId, NarrationId};
use crate::time::Tick;
use serde::{Deserialize, Serialize};

/// How urgent a text is (narrator scheduling, GDD/architecture §5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Priority {
    /// Background pools (small talk).
    Pool,
    /// Needed soon (review published tomorrow).
    Soon,
    /// On screen now.
    Now,
}

/// Score band, so the narrator's tone matches the number without seeing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ScoreBand {
    /// < 5.
    Bad,
    /// 5–6.9.
    Mixed,
    /// 7–8.4.
    Good,
    /// 8.5–9.4.
    Great,
    /// ≥ 9.5.
    Superb,
}

impl ScoreBand {
    /// Band for a 0–10 score.
    pub fn of(score: f64) -> ScoreBand {
        match score {
            s if s < 5.0 => ScoreBand::Bad,
            s if s < 7.0 => ScoreBand::Mixed,
            s if s < 8.5 => ScoreBand::Good,
            s if s < 9.5 => ScoreBand::Great,
            _ => ScoreBand::Superb,
        }
    }
}

/// Who the text is about (guest card, ~6–10 lines in a prompt).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuestFacts {
    /// Guest id (for caching).
    pub guest: GuestId,
    /// First name (the only name the text may use).
    pub first_name: String,
    /// Archetype.
    pub archetype: Archetype,
    /// Language to write in.
    pub lang: Lang,
    /// Party size.
    pub party: u8,
    /// Wishlist.
    pub wishlist: Vec<Attraction>,
}

/// Facts for each kind of text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NarrationCard {
    /// Guest review, ≤ 60 words. `tags[0]` is the highlight; a negative tag is the complaint.
    Review {
        /// Guest.
        guest: GuestFacts,
        /// Booking.
        booking: BookingId,
        /// Nights stayed.
        nights: u32,
        /// Room key, e.g. `"attic"`.
        room: String,
        /// Band (the narrator never sees the exact score).
        band: ScoreBand,
        /// One to three fact tags.
        tags: Vec<FactTag>,
    },
    /// Guest bio/life story, revealed over a stay, ≤ 3 × 40 words.
    GuestBio {
        /// Guest.
        guest: GuestFacts,
        /// Backstory beat keys from sim-content.
        beats: Vec<String>,
    },
    /// Pre-arrival guest message, ≤ 40 words.
    GuestMessage {
        /// Guest.
        guest: GuestFacts,
        /// Topic.
        topic: MessageTopic,
    },
    /// Breakfast chat, two or three lines, ≤ 50 words.
    BreakfastChat {
        /// Guest.
        guest: GuestFacts,
        /// Story beat key.
        beat: String,
        /// Mood 0–1.
        mood: f64,
        /// Season (something to talk about).
        season: Season,
    },
    /// Answer to a local question, using only the tip card's facts, ≤ 50 words.
    TipAnswer {
        /// Guest.
        guest: GuestFacts,
        /// Tip card key in sim-content's local facts.
        tip: String,
        /// The facts the answer may use (copied from content).
        facts: Vec<String>,
    },
    /// One line from a family member, ≤ 25 words.
    FamilyLine {
        /// Role.
        role: MemberRole,
        /// Member name.
        name: String,
        /// Need that drives the line.
        need: Need,
        /// Mood 0–1.
        mood: f64,
    },
    /// Event flavour, ≤ 60 words.
    EventFlavour {
        /// Card key.
        card: String,
        /// Chosen option label key, if resolved.
        option: Option<String>,
        /// Names involved.
        names: Vec<String>,
    },
    /// Letter from the municipality or a neighbour, ≤ 60 words.
    Letter {
        /// Sender key, e.g. `"municipality"`, `"neighbour"`.
        from: String,
        /// Rule or complaint key.
        subject: String,
        /// Fine in whole euros, if any (the only number the letter may contain).
        fine_euros: Option<i64>,
    },
    /// Year-end epilogue, ≤ 120 words.
    Epilogue {
        /// Year number (1–3).
        year: u32,
        /// Life-score parts 0–100 (money, family, reputation, community, compliance).
        parts: [u8; 5],
        /// Highlight keys.
        highlights: Vec<String>,
    },
}

/// A request for text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NarrationRequest {
    /// Id; the narrator stores text under it.
    pub id: NarrationId,
    /// Facts.
    pub card: NarrationCard,
    /// Priority.
    pub priority: Priority,
    /// Requested at.
    pub requested: Tick,
    /// Should be ready by (templates fill in if not).
    pub due: Tick,
}

/// Requests waiting to be picked up by the narrator. The frontend drains it each frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct NarrationOutbox {
    /// Pending requests, in emission order.
    pub pending: Vec<NarrationRequest>,
}
